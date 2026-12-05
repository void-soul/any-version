//! 让 CodeBuddy CN 客户端看到共享会话：catalog 归属收敛（共享模式）+ legacy 重导入（非共享模式）。
//!
//! ## 背景：1.122.1 把会话索引搬到了独立 catalog 库
//!
//! CodeBuddy CN **1.122.1** 起把会话索引从 `codebuddy-sessions.vscdb` 迁到
//! `~/.codebuddy/codebuddy.db` 的 `conversations` 表，vscdb 的 `session:*` 降级为
//! **legacy index**（只在 legacy 迁移时导入一次）。客户端列表只读 catalog：
//!
//! ```sql
//! SELECT ... FROM conversations
//! WHERE user_id = ? [AND workspace_key = ?] AND deleted_at IS NULL AND discovery_empty = 0
//! ```
//!
//! —— 不 JOIN 任何表，所以**列表可见性只取决于 `conversations.user_id`**。
//!
//! ## 为什么官方 marker 通道救不了共享模式
//!
//! 客户端确实留了重置通道：catalog 库同目录的 `.codebuddy-internal-migrated` 文件会让
//! `LegacyHistoryImport.ensureImported` 清掉 `migrations` 里的
//! `codebuddy-ide-4-conversation-index-v1` 并重新扫 legacy index 导入。但导入判定是：
//!
//! ```js
//! function o8e(targetUserId, incoming, existing) {   // existing 按 id 查，不带 user_id
//!   if (!existing) return { kind: "insert", conversation: incoming };
//!   if (existing.userId !== targetUserId || existing.deleted || existing.runtimeProvider !== "codebuddy-ide-4")
//!     return { kind: "skip" };
//! ```
//!
//! `conversations.id` 是**全局主键**，同一 conversationId 只能归属一个 user_id。
//! 共享模式下所有账号共用同一批 id，先导入的账号占住 id，后导入的账号全部 skip。
//! 真机（2026-12-04 日志）：`importable=243 inserted=0 updated=0 skipped=243`。
//!
//! 所以共享模式必须像收敛 vscdb 那样**直接收敛 catalog 的 `user_id`**；
//! marker 只在非共享模式（每账号各自 id、导入不会 skip）下有效。
//!
//! ## 只动 `conversations`
//!
//! `catalog_applied_events` / `conversation_runtime_sources` 的主键与唯一索引都含 `user_id`，
//! 改它们可能撞约束；两者都不参与列表查询（`getSnapshot` 不 JOIN），客户端会按需重建 runtime 绑定，
//! 因此本模块**只改 `conversations.user_id`**，其它表一律不动。
//!
//! ## 约定
//!
//! - 只在客户端已退出时执行（切号链路用 `ensure_not_running` 保证）。
//! - 先 `VACUUM INTO` 做一致性备份（catalog 库带 WAL，直接拷文件可能丢 WAL 里的行）。
//! - 幂等：没有需要改的行就不备份、不写库。
//! - 失败只记日志，**不阻断切号** —— 会话正文与 vscdb 归属此时已经落定。

use super::*;
use std::path::PathBuf;

/// 客户端识别的 legacy 重置 marker 文件名（`out/main.js` 常量 `SQ`）。
const RESET_MARKER_NAME: &str = ".codebuddy-internal-migrated";

/// 客户端读 marker 内容的体积上限（`bQ = 1024`）；超过就不读内容，但仍然会消费。
const MARKER_MAX_BYTES: usize = 1024;

/// catalog 库文件名（`out/main.js`：`CODEBUDDY_CONFIG_DIR` 或 `~/.codebuddy` 下的 `codebuddy.db`）。
const CATALOG_DB_NAME: &str = "codebuddy.db";

/// catalog 库所在目录。
///
/// 口径与客户端一致：`CODEBUDDY_CONFIG_DIR` 是绝对路径时用它，否则 `~/.codebuddy`
/// （客户端对非绝对路径的 env 会直接抛错，我们同样不采纳）。
pub(super) fn catalog_dir_from(env_value: Option<&str>, home: &Path) -> PathBuf {
    match env_value.map(str::trim).filter(|v| !v.is_empty()) {
        Some(dir) if Path::new(dir).is_absolute() => PathBuf::from(dir),
        _ => home.join(".codebuddy"),
    }
}

fn catalog_dir() -> Result<PathBuf, String> {
    let home = dirs::home_dir().ok_or_else(|| "无法获取用户主目录".to_string())?;
    let env = std::env::var("CODEBUDDY_CONFIG_DIR").ok();
    Ok(catalog_dir_from(env.as_deref(), &home))
}

fn catalog_db_path() -> Result<PathBuf, String> {
    Ok(catalog_dir()?.join(CATALOG_DB_NAME))
}

/// 读源账号在 catalog 里的置顶会话：`conversationId -> pinned_at`（毫秒）。
///
/// 非共享模式用：客户端 importer 的 `toCatalogEntry` 优先读 vscdb `session:%` 元数据里的
/// `pinned` / `pinnedAt`（工作区 `index.json` 只是 fallback），所以把源账号的 pin 注入
/// vscdb 记录就能带到目标账号。共享模式不需要 —— catalog 行原地改 `user_id`，pin 天然保留。
///
/// catalog 库 / 表 / 列不存在（旧版本）→ 返回空表，不报错（pin 携带是锦上添花，不阻断切号）。
pub(super) fn read_catalog_pins(
    source_uid: &str,
) -> Result<std::collections::HashMap<String, i64>, String> {
    read_catalog_pins_at(&catalog_db_path()?, source_uid)
}

fn read_catalog_pins_at(
    db_path: &Path,
    source_uid: &str,
) -> Result<std::collections::HashMap<String, i64>, String> {
    let mut pins = std::collections::HashMap::new();
    if !db_path.is_file() {
        eprintln!(
            "[Buddy CN Transfer] 置顶携带跳过：catalog 库不存在（{}）",
            db_path.display()
        );
        return Ok(pins);
    }
    // 只读打开：这一步只是读源账号的置顶状态，绝不能顺手写库
    let connection = rusqlite::Connection::open_with_flags(
        db_path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .map_err(|e| {
        format!(
            "打开 CodeBuddy CN catalog 库失败: path={}, error={}",
            db_path.display(),
            e
        )
    })?;
    let columns = {
        let mut statement = connection
            .prepare("PRAGMA table_info(conversations)")
            .map_err(|e| format!("读取 catalog 会话表结构失败: {}", e))?;
        let rows = statement
            .query_map([], |row| row.get::<_, String>(1))
            .map_err(|e| format!("读取 catalog 会话表结构失败: {}", e))?;
        let mut names = std::collections::HashSet::new();
        for row in rows.flatten() {
            names.insert(row.to_ascii_lowercase());
        }
        names
    };
    if !columns.contains("id") || !columns.contains("pinned") {
        return Ok(pins);
    }
    let pinned_at_expression = if columns.contains("pinned_at") {
        "pinned_at"
    } else {
        "0"
    };
    let sql = format!(
        "SELECT id, {} FROM conversations WHERE user_id = ?1 AND pinned = 1",
        pinned_at_expression
    );
    let mut statement = connection
        .prepare(&sql)
        .map_err(|e| format!("读取 catalog 置顶会话失败: {}", e))?;
    let rows = statement
        .query_map(rusqlite::params![source_uid], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, Option<i64>>(1)?))
        })
        .map_err(|e| format!("读取 catalog 置顶会话失败: {}", e))?;
    for row in rows {
        let (id, pinned_at) = row.map_err(|e| format!("读取 catalog 置顶会话失败: {}", e))?;
        pins.insert(id, pinned_at.unwrap_or(0));
    }
    eprintln!(
        "[Buddy CN Transfer] 源账号 {} 的 catalog 置顶会话 {} 条（pin 携带来源）",
        source_uid,
        pins.len()
    );
    Ok(pins)
}

/// 共享模式：把 catalog 里**全部**会话的归属收敛到 `target_uid`，返回改动的行数。
///
/// 幂等：已经全部归属目标 uid 时不备份、不写库，返回 0。
pub(super) fn reassign_catalog_user_id(
    target_uid: &str,
    backup_root: &Path,
) -> Result<usize, String> {
    reassign_catalog_user_id_at(&catalog_db_path()?, target_uid, backup_root)
}

fn reassign_catalog_user_id_at(
    db_path: &Path,
    target_uid: &str,
    backup_root: &Path,
) -> Result<usize, String> {
    if !db_path.is_file() {
        return Ok(0);
    }
    reject_symlink_if_exists(db_path)?;
    let mut connection = rusqlite::Connection::open(db_path).map_err(|e| {
        format!(
            "打开 CodeBuddy CN catalog 库失败: path={}, error={}",
            db_path.display(),
            e
        )
    })?;
    connection
        .busy_timeout(std::time::Duration::from_secs(5))
        .map_err(|e| format!("设置 CodeBuddy CN catalog 库超时失败: {}", e))?;

    let pending: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM conversations WHERE user_id != ?1",
            rusqlite::params![target_uid],
            |row| row.get(0),
        )
        .map_err(|e| format!("统计 CodeBuddy CN catalog 待收敛会话失败: {}", e))?;
    if pending == 0 {
        return Ok(0);
    }

    std::fs::create_dir_all(backup_root).map_err(|e| {
        format!(
            "创建 CodeBuddy CN catalog 备份目录失败: path={}, error={}",
            backup_root.display(),
            e
        )
    })?;
    let backup = backup_root.join(CATALOG_DB_NAME);
    if backup.exists() {
        std::fs::remove_file(&backup).map_err(|e| {
            format!(
                "清理旧的 CodeBuddy CN catalog 备份失败: path={}, error={}",
                backup.display(),
                e
            )
        })?;
    }
    // VACUUM INTO 生成一致性快照（含 WAL 里的行），比直接拷文件可靠。
    connection
        .execute_batch(&format!(
            "VACUUM INTO '{}'",
            backup.to_string_lossy().replace('\'', "''")
        ))
        .map_err(|e| {
            format!(
                "备份 CodeBuddy CN catalog 库失败: path={}, error={}",
                backup.display(),
                e
            )
        })?;

    let transaction = connection
        .transaction()
        .map_err(|e| format!("开启 CodeBuddy CN catalog 事务失败: {}", e))?;
    let changed = transaction
        .execute(
            "UPDATE conversations SET user_id = ?1 WHERE user_id != ?1",
            rusqlite::params![target_uid],
        )
        .map_err(|e| format!("收敛 CodeBuddy CN catalog 会话归属失败: {}", e))?;
    transaction
        .commit()
        .map_err(|e| format!("提交 CodeBuddy CN catalog 事务失败: {}", e))?;
    Ok(changed)
}

/// 非共享模式：写官方 marker，请客户端下次启动重新导入 legacy index。
///
/// 返回 `Ok(None)` 表示「catalog 目录不存在，没写」；`Ok(Some(path))` 表示 marker 已就位。
pub(super) fn request_legacy_index_reimport(reason: &str) -> Result<Option<PathBuf>, String> {
    let dir = catalog_dir()?;
    if !dir.is_dir() {
        return Ok(None);
    }
    let marker = dir.join(RESET_MARKER_NAME);
    if marker.is_file() {
        return Ok(Some(marker));
    }
    let content = marker_content(reason);
    crate::commands::buddy::store::write_atomic(&marker, &content).map_err(|e| {
        format!(
            "写入 legacy 索引重置标记失败: path={}, error={e}",
            marker.display()
        )
    })?;
    Ok(Some(marker))
}

/// marker 内容：给人看的排查线索，客户端不解析（`lstat().isFile()` 即消费）。
fn marker_content(reason: &str) -> String {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut content = format!(
        "kira: request legacy conversation index re-import (epoch={stamp})\nreason={reason}\n"
    );
    if content.len() > MARKER_MAX_BYTES {
        content.truncate(MARKER_MAX_BYTES);
    }
    content
}

/// 切号改过 vscdb 归属后调用：按模式选机制，失败只记日志、不阻断切号。
pub(super) fn note_vscdb_ownership_changed(
    target_uid: &str,
    rows: usize,
    shared: bool,
    backup_root: &Path,
) {
    if shared {
        match reassign_catalog_user_id(target_uid, backup_root) {
            Ok(changed) => eprintln!(
                "[Buddy CN Transfer] 共享模式：catalog 会话归属已收敛到 userId={}（改动 {} 行；vscdb 收敛 {} 行）",
                target_uid, changed, rows
            ),
            Err(error) => eprintln!(
                "[Buddy CN Transfer] 收敛 catalog 会话归属失败（不影响本次切换，但客户端可能看不到会话）: {error}"
            ),
        }
        return;
    }
    match request_legacy_index_reimport(&format!(
        "switch target_uid={target_uid} reassigned_rows={rows}"
    )) {
        Ok(Some(path)) => eprintln!(
            "[Buddy CN Transfer] 非共享模式：已请求客户端重新导入 legacy 会话索引（marker={}）",
            path.display()
        ),
        Ok(None) => eprintln!(
            "[Buddy CN Transfer] 未找到 CodeBuddy catalog 目录，跳过 legacy 索引重置标记"
        ),
        Err(error) => eprintln!(
            "[Buddy CN Transfer] 写 legacy 索引重置标记失败（不影响本次切换，但客户端可能看不到会话）: {error}"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "kira-catalog-ownership-{tag}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("建临时目录");
        dir
    }

    /// 建一个最小 catalog 库（只含 `conversations` 的相关列）。
    fn seed_catalog(db_path: &Path, rows: &[(&str, &str)]) {
        let connection = rusqlite::Connection::open(db_path).expect("建 catalog 库");
        connection
            .execute_batch(
                "CREATE TABLE conversations (
                    id TEXT PRIMARY KEY, user_id TEXT NOT NULL, workspace TEXT NOT NULL,
                    title TEXT NOT NULL DEFAULT '', created_at INTEGER NOT NULL,
                    last_message_at INTEGER NOT NULL, deleted_at INTEGER,
                    discovery_empty INTEGER NOT NULL DEFAULT 0
                 );",
            )
            .expect("建表");
        for (id, user_id) in rows {
            connection
                .execute(
                    "INSERT INTO conversations (id, user_id, workspace, created_at, last_message_at)
                     VALUES (?1, ?2, 'e:/ws', 1, 2)",
                    rusqlite::params![id, user_id],
                )
                .expect("插行");
        }
    }

    fn owners(db_path: &Path) -> Vec<(String, String)> {
        let connection = rusqlite::Connection::open(db_path).expect("读 catalog 库");
        let mut statement = connection
            .prepare("SELECT id, user_id FROM conversations ORDER BY id")
            .expect("准备查询");
        let rows = statement
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })
            .expect("查询");
        rows.map(|row| row.expect("读行")).collect()
    }

    #[test]
    fn catalog_dir_falls_back_to_home_when_env_is_unusable() {
        let home = Path::new("/home/user");
        assert_eq!(catalog_dir_from(None, home), home.join(".codebuddy"));
        assert_eq!(catalog_dir_from(Some("  "), home), home.join(".codebuddy"));
        // 客户端对非绝对路径的 env 直接抛错，我们同样不采纳
        assert_eq!(
            catalog_dir_from(Some("relative/dir"), home),
            home.join(".codebuddy")
        );
    }

    #[test]
    fn catalog_dir_prefers_absolute_env() {
        let home = Path::new("/home/user");
        let absolute = if cfg!(windows) { "D:\\cfg" } else { "/etc/cfg" };
        assert_eq!(
            catalog_dir_from(Some(absolute), home),
            PathBuf::from(absolute)
        );
    }

    #[test]
    fn marker_content_stays_within_client_read_limit() {
        let content = marker_content(&"x".repeat(4096));
        assert!(content.len() <= MARKER_MAX_BYTES);
        assert!(content.contains("legacy conversation index re-import"));
    }

    #[test]
    fn missing_catalog_db_is_a_no_op() {
        let dir = temp_dir("missing");
        let changed = reassign_catalog_user_id_at(
            &dir.join("codebuddy.db"),
            "target",
            &dir.join("backup"),
        )
        .expect("库不存在不应报错");
        assert_eq!(changed, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn shared_mode_converges_every_owner_to_target() {
        let dir = temp_dir("converge");
        let db = dir.join("codebuddy.db");
        seed_catalog(
            &db,
            &[
                ("a", "uid-a"),
                ("b", "uid-b"),
                ("c", "target"),
                ("d", ""),
            ],
        );
        let backup_root = dir.join("backup");
        let changed = reassign_catalog_user_id_at(&db, "target", &backup_root).expect("收敛");
        assert_eq!(changed, 3, "除已是目标的 1 行外都要改");
        assert_eq!(
            owners(&db),
            vec![
                ("a".to_string(), "target".to_string()),
                ("b".to_string(), "target".to_string()),
                ("c".to_string(), "target".to_string()),
                ("d".to_string(), "target".to_string()),
            ]
        );
        // 备份必须是可读的一致性快照
        let backup = backup_root.join(CATALOG_DB_NAME);
        assert!(backup.is_file(), "必须留下可回滚的备份");
        assert_eq!(owners(&backup).len(), 4, "备份应含全部行");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn converging_twice_is_idempotent_and_skips_backup() {
        let dir = temp_dir("idempotent");
        let db = dir.join("codebuddy.db");
        seed_catalog(&db, &[("a", "uid-a"), ("b", "uid-b")]);
        let backup_root = dir.join("backup");
        assert_eq!(
            reassign_catalog_user_id_at(&db, "target", &backup_root).expect("首次收敛"),
            2
        );
        let backup = backup_root.join(CATALOG_DB_NAME);
        assert!(backup.is_file());
        std::fs::remove_file(&backup).expect("删备份以验证第二次不重建");

        assert_eq!(
            reassign_catalog_user_id_at(&db, "target", &backup_root).expect("二次收敛"),
            0,
            "已全部归属目标时不应再改"
        );
        assert!(!backup.exists(), "无改动时不应重新备份");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_visibility_only_depends_on_conversations_user_id() {
        // 与客户端 getSnapshot 同口径：只按 user_id + deleted_at + discovery_empty 过滤，不 JOIN 其它表
        let dir = temp_dir("visibility");
        let db = dir.join("codebuddy.db");
        seed_catalog(&db, &[("a", "uid-a"), ("b", "target")]);
        reassign_catalog_user_id_at(&db, "target", &dir.join("backup")).expect("收敛");
        let connection = rusqlite::Connection::open(&db).expect("打开");
        let visible: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM conversations
                 WHERE user_id = ?1 AND deleted_at IS NULL AND discovery_empty = 0",
                rusqlite::params!["target"],
                |row| row.get(0),
            )
            .expect("查询");
        assert_eq!(visible, 2);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
