//! CodeBuddy CLI 的会话共享（junction 接管）与切号时的目录归属收敛。
//!
//! 背景：cbc 的会话存在**一个**家目录里（默认 `~/.codebuddy`，或 `CODEBUDDY_CONFIG_DIR`
//! 指向的目录），其中 `codebuddy.db` 的 `conversations` 表按 `user_id` 过滤会话，
//! 正文在 `projects/<工作区>/<会话id>.jsonl`。所以「切号后看不到旧会话」不是数据没了，
//! 是会话行的归属还挂在旧账号上。
//!
//! 本模块做两件事：
//! 1. **junction 接管**：受管 home `<data>/buddy/codebuddy_cli/home` 建成指向用户真实
//!    CLI 家目录的 junction。CLI 照旧读写用户原本的数据（零拷贝、不搬家），
//!    我们只是多了一条受管路径（换机/迁盘时可重建）。
//! 2. **归属收敛**：切号时把 catalog 里属于旧账号的会话行改到新账号名下，
//!    新账号打开 CLI 立刻看到同一批会话 —— 这就是「快速同步会话」。
//!
//! 对齐参考仓 cockpit-tools `codebuddy_session_transfer.rs::remap_catalog_database_user_id`
//! 与本仓库 CodeBuddy CN 的共享会话（junction）模式。

use std::path::{Path, PathBuf};

/// 受管 home：启动 cbc 时作为 `CODEBUDDY_CONFIG_DIR` 传入。
pub(crate) fn managed_home() -> PathBuf {
    cli_root().join("home")
}

/// CLI 账号库根目录（`<数据目录>/buddy/codebuddy_cli`）。
fn cli_root() -> PathBuf {
    crate::commands::foundation::get_data_dir()
        .join("buddy")
        .join("codebuddy_cli")
}

/// 用户真实的 CLI 家目录（cbc 未设 `CODEBUDDY_CONFIG_DIR` 时的默认位置）。
fn user_home() -> Result<PathBuf, String> {
    Ok(dirs::home_dir()
        .ok_or("无法定位用户主目录")?
        .join(".codebuddy"))
}

/// 路径是不是重解析点（junction / 符号链接）。
///
/// Windows 上 junction 是「目录 + 重解析点」，`file_type().is_symlink()` 对它返回
/// false，所以必须查 `FILE_ATTRIBUTE_REPARSE_POINT`（与共享会话模块同一套判定）。
fn is_reparse_point(path: &Path) -> bool {
    let Ok(metadata) = std::fs::symlink_metadata(path) else {
        return false;
    };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return true;
        }
    }
    metadata.file_type().is_symlink()
}

/// 路径是否存在（含指向已删目标的死链接）。
fn path_exists(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok()
}

/// 受管 home 当前是否已经指向用户真实家目录。
fn links_to(path: &Path, target: &Path) -> bool {
    if !is_reparse_point(path) {
        return false;
    }
    match (std::fs::canonicalize(path), std::fs::canonicalize(target)) {
        (Ok(actual), Ok(expected)) => actual == expected,
        _ => false,
    }
}

/// 把源目录里缺少的条目并进目标目录（只搬缺的，可重复执行）。
///
/// 链接用 `rename` 整体搬：复制会把链接展开成目录内容，`rename` 只动链接本体，
/// 目标目录不受影响。
fn merge_missing(source: &Path, target: &Path) -> Result<(), String> {
    let entries = match std::fs::read_dir(source) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => {
            return Err(format!(
                "读取目录失败: path={}, error={}",
                source.display(),
                error
            ))
        }
    };
    for entry in entries.flatten() {
        let from = entry.path();
        let to = target.join(entry.file_name());
        if path_exists(&to) {
            continue;
        }
        if is_reparse_point(&from) {
            std::fs::rename(&from, &to).map_err(|error| {
                format!(
                    "迁移 CodeBuddy CLI 目录里的链接失败: from={}, error={}",
                    from.display(),
                    error
                )
            })?;
            continue;
        }
        if from.is_dir() {
            std::fs::create_dir_all(&to)
                .map_err(|error| format!("创建目录失败: path={}, error={}", to.display(), error))?;
            merge_missing(&from, &to)?;
        } else {
            std::fs::copy(&from, &to).map_err(|error| {
                format!("复制文件失败: from={}, error={}", from.display(), error)
            })?;
        }
    }
    Ok(())
}

/// 删除链接本体（绝不碰它指向的内容）。
///
/// Windows 上 `RemoveDirectory` 对 junction 会按「目标非空」判定，报 Access Denied；
/// `cmd /c rmdir` 才是「只删链接本体」的入口。Unix 上符号链接直接 unlink。
fn remove_link(path: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        let output = crate::commands::hidden_cmd::hidden_cmd("cmd")
            .arg("/c")
            .arg("rmdir")
            .arg(path.as_os_str())
            .output()
            .map_err(|error| format!("删除链接失败: path={}, error={}", path.display(), error))?;
        if output.status.success() {
            return Ok(());
        }
    }
    // 兜底：空目标的 junction 用 remove_dir 也能删掉，符号链接用 remove_file。
    let removed = if path.is_dir() {
        std::fs::remove_dir(path)
    } else {
        std::fs::remove_file(path)
    };
    removed.map_err(|error| format!("删除链接失败: path={}, error={}", path.display(), error))
}

/// 删除目录树，但**绝不跟随链接**：链接只删本体，不动它指向的内容。
///
/// `remove_dir_all` 在 Windows 上会走进 junction，把被接管目录的数据删光，
/// 所以这里自己递归，遇到重解析点立刻停手。
fn remove_tree_without_following_links(path: &Path) -> Result<(), String> {
    let metadata = match std::fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => {
            return Err(format!(
                "读取目录失败: path={}, error={}",
                path.display(),
                error
            ))
        }
    };
    if is_reparse_point(path) {
        return remove_link(path);
    }
    if metadata.is_dir() {
        let entries = std::fs::read_dir(path)
            .map_err(|error| format!("读取目录失败: path={}, error={}", path.display(), error))?;
        for entry in entries.flatten() {
            remove_tree_without_following_links(&entry.path())?;
        }
        return std::fs::remove_dir(path)
            .map_err(|error| format!("删除目录失败: path={}, error={}", path.display(), error));
    }
    std::fs::remove_file(path)
        .map_err(|error| format!("删除文件失败: path={}, error={}", path.display(), error))
}

/// 确保受管 home 是指向用户真实 CLI 家目录的 junction，返回受管路径。
///
/// - 新机器：用户家目录不存在 → 先建出来再连（不留手工步骤）；
/// - 旧机器：受管 home 是遗留的真实目录 → 内容并进用户家目录后再换成链接；
/// - 已就位：直接返回（幂等，零开销）。
pub(crate) fn ensure_managed_home() -> Result<PathBuf, String> {
    let managed = managed_home();
    ensure_managed_home_at(&managed, &user_home()?)?;
    Ok(managed)
}

/// `ensure_managed_home` 的路径注入版（便于测试）。
pub(crate) fn ensure_managed_home_at(managed: &Path, user: &Path) -> Result<(), String> {
    std::fs::create_dir_all(user).map_err(|error| {
        format!(
            "创建 CodeBuddy CLI 家目录失败: path={}, error={}",
            user.display(),
            error
        )
    })?;

    if links_to(managed, user) {
        return Ok(());
    }

    if is_reparse_point(managed) {
        // 陈旧链接（指向别处，或目标已被删）：先摘掉，否则 mklink 撞「文件已存在」。
        remove_link(managed)?;
    } else if path_exists(managed) {
        // 受管 home 是真实目录（历史遗留）→ 先把内容并进用户家目录，绝不丢数据。
        merge_missing(managed, user)?;
        remove_tree_without_following_links(managed)?;
    }

    if let Some(parent) = managed.parent() {
        std::fs::create_dir_all(parent).map_err(|error| {
            format!(
                "创建 CodeBuddy CLI 受管目录失败: path={}, error={}",
                parent.display(),
                error
            )
        })?;
    }
    crate::commands::cache::create_junction(managed, user)?;
    Ok(())
}

/// catalog 数据库路径（受管 home 下的 `codebuddy.db`）。
pub(crate) fn catalog_path(managed_home: &Path) -> PathBuf {
    managed_home.join("codebuddy.db")
}

/// 把 catalog 里属于旧账号的会话行改到新账号名下，返回改写行数。
///
/// 只改 `conversations` 与 `conversation_runtime_sources`：
/// 其余表（用量、文件变更台账等）按会话 id 关联，归属跟着会话走即可。
///
/// 数据库不存在（cbc 从没跑过）时静默返回 0 —— 那时本来就没有会话可同步。
pub(crate) fn remap_catalog_user_id(
    db_path: &Path,
    source_uid: &str,
    target_uid: &str,
) -> Result<usize, String> {
    if source_uid.trim().is_empty() || target_uid.trim().is_empty() || source_uid == target_uid {
        return Ok(0);
    }
    if !db_path.exists() {
        return Ok(0);
    }
    let connection = rusqlite::Connection::open(db_path)
        .map_err(|error| format!("打开 CodeBuddy CLI 会话库失败: {}", error))?;
    if !table_exists(&connection, "conversations")? {
        return Ok(0);
    }
    let changed = connection
        .execute(
            "UPDATE conversations SET user_id = ?1 WHERE user_id = ?2",
            rusqlite::params![target_uid, source_uid],
        )
        .map_err(|error| format!("改写 CodeBuddy CLI 会话归属失败: {}", error))?;
    if table_exists(&connection, "conversation_runtime_sources")? {
        let _ = connection.execute(
            "UPDATE conversation_runtime_sources SET user_id = ?1 WHERE user_id = ?2",
            rusqlite::params![target_uid, source_uid],
        );
    }
    Ok(changed)
}

fn table_exists(connection: &rusqlite::Connection, name: &str) -> Result<bool, String> {
    connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)",
            [name],
            |row| row.get::<_, i64>(0),
        )
        .map(|exists| exists != 0)
        .map_err(|error| format!("读取 CodeBuddy CLI 会话库结构失败: {}", error))
}

/// 切号前的会话库备份目录（只备份一次，之后靠 catalog 自己维护）。
///
/// 改写 `conversations.user_id` 是在动用户自己的库，出错要能退回去，
/// 所以第一次改写前先留一份完整副本。
pub(crate) fn backup_catalog_once(db_path: &Path) -> Result<Option<PathBuf>, String> {
    let root = cli_root();
    backup_catalog_once_at(
        &root.join("catalog-backup.json"),
        &root.join("backups").join("catalog"),
        db_path,
    )
}

/// `backup_catalog_once` 的路径注入版（便于测试）。
pub(crate) fn backup_catalog_once_at(
    marker: &Path,
    backup_dir: &Path,
    db_path: &Path,
) -> Result<Option<PathBuf>, String> {
    if path_exists(marker) {
        return Ok(None);
    }
    std::fs::create_dir_all(backup_dir).map_err(|error| {
        format!(
            "创建 CodeBuddy CLI 会话库备份目录失败: path={}, error={}",
            backup_dir.display(),
            error
        )
    })?;
    let stamp = chrono::Utc::now().timestamp_millis();
    let mut copied = Vec::new();
    for suffix in ["", "-wal", "-shm"] {
        let source = PathBuf::from(format!("{}{}", db_path.display(), suffix));
        if !source.exists() {
            continue;
        }
        let target = backup_dir.join(format!("{}{}", stamp, suffix));
        std::fs::copy(&source, &target).map_err(|error| {
            format!(
                "备份 CodeBuddy CLI 会话库失败: from={}, error={}",
                source.display(),
                error
            )
        })?;
        copied.push(target);
    }
    if copied.is_empty() {
        return Ok(None);
    }
    if let Some(parent) = marker.parent() {
        std::fs::create_dir_all(parent).map_err(|error| {
            format!(
                "创建 CodeBuddy CLI 备份标记目录失败: path={}, error={}",
                parent.display(),
                error
            )
        })?;
    }
    std::fs::write(marker, serde_json::json!({ "backupAt": stamp }).to_string())
        .map_err(|error| format!("写入 CodeBuddy CLI 会话库备份标记失败: {}", error))?;
    Ok(Some(backup_dir.to_path_buf()))
}

#[cfg(test)]
#[path = "sessions/tests.rs"]
mod tests;
