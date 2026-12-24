use std::path::{Path, PathBuf};

use rusqlite::{params, Connection};

use super::commands::get_task;
use super::db::{new_id, now_ts, with_conn, with_transaction};
use super::logs::record_op;
use super::models::TaskAttachment;

const ATTACHMENT_SELECT: &str =
    "SELECT id, task_id, file_name, file_path, size_bytes, created_at FROM task_attachments";

fn map_attachment(row: &rusqlite::Row<'_>) -> rusqlite::Result<TaskAttachment> {
    Ok(TaskAttachment {
        id: row.get(0)?,
        task_id: row.get(1)?,
        file_name: row.get(2)?,
        file_path: row.get(3)?,
        size_bytes: row.get(4)?,
        created_at: row.get(5)?,
    })
}

fn get_attachment(conn: &Connection, id: &str) -> Result<TaskAttachment, String> {
    conn.query_row(
        &format!("{ATTACHMENT_SELECT} WHERE id = ?1"),
        [id],
        map_attachment,
    )
    .map_err(|e| match e {
        rusqlite::Error::QueryReturnedNoRows => "附件记录不存在".to_string(),
        other => other.to_string(),
    })
}

pub(crate) fn list_attachments(
    conn: &Connection,
    task_id: &str,
) -> Result<Vec<TaskAttachment>, String> {
    list_attachments_in(conn, task_id, &attachments_root())
}

/// 列出附件，并把路径定位到当前附件目录 `base`。
pub(crate) fn list_attachments_in(
    conn: &Connection,
    task_id: &str,
    base: &Path,
) -> Result<Vec<TaskAttachment>, String> {
    let mut stmt = conn
        .prepare(&format!(
            "{ATTACHMENT_SELECT} WHERE task_id = ?1 ORDER BY created_at DESC"
        ))
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([task_id], map_attachment)
        .map_err(|e| e.to_string())?;
    let mut items = rows
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())?;
    for item in &mut items {
        item.file_path = resolve_path(base, task_id, &item.file_path);
    }
    Ok(items)
}

/// 副本在当前附件目录下的位置：`base/<任务 id>/<存储文件名>`。
///
/// 数据库里的 `file_path` 是添加附件时的绝对路径，更换数据目录或从备份恢复后，
/// 其目录部分会失效，因此只取文件名，目录一律以当前配置为准。
fn managed_path(base: &Path, task_id: &str, stored: &str) -> Option<PathBuf> {
    let name = stored.rsplit(['/', '\\']).next()?;
    if matches!(name, "" | "." | "..") {
        return None;
    }
    Some(base.join(task_id).join(name))
}

/// 优先使用当前目录下的副本；它不存在而原记录路径仍有效时，才沿用原记录路径。
fn resolve_path(base: &Path, task_id: &str, stored: &str) -> String {
    match managed_path(base, task_id, stored) {
        Some(path) if path.is_file() || !Path::new(stored).is_file() => {
            path.to_string_lossy().into_owned()
        }
        _ => stored.to_string(),
    }
}

fn clean_file_name(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_control() || matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect()
}

/// 执行会复制文件的操作；失败（含事务提交失败）时删除本次已复制的副本。
/// 数据库会回滚，文件不会，不清理就会留下没有记录的孤儿文件。
pub(crate) fn with_copy_cleanup<T>(
    f: impl FnOnce(&mut Vec<PathBuf>) -> Result<T, String>,
) -> Result<T, String> {
    let mut copied = Vec::new();
    let result = f(&mut copied);
    if result.is_err() {
        for path in &copied {
            let _ = std::fs::remove_file(path);
            // 只有目录已空时才会成功，不影响该任务原有的附件。
            if let Some(dir) = path.parent() {
                let _ = std::fs::remove_dir(dir);
            }
        }
    }
    result
}

pub(crate) fn add_attachments_from(
    conn: &Connection,
    task_id: &str,
    base_dir: &Path,
    paths: &[String],
    copied: &mut Vec<PathBuf>,
) -> Result<Vec<TaskAttachment>, String> {
    get_task(conn, task_id)?;
    let dir = base_dir.join(task_id);
    std::fs::create_dir_all(&dir).map_err(|e| format!("创建附件目录失败: {e}"))?;
    let mut added = Vec::new();
    for raw_path in paths {
        let src = Path::new(raw_path);
        if !src.is_file() {
            return Err(format!("文件不存在或不是普通文件: {raw_path}"));
        }
        let file_name = src
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "file".to_string());
        let id = new_id("att");
        let dest = dir.join(format!("{id}_{}", clean_file_name(&file_name)));
        // 先登记再复制：复制到一半失败也会留下不完整的文件。
        copied.push(dest.clone());
        std::fs::copy(src, &dest).map_err(|e| format!("复制附件「{file_name}」失败: {e}"))?;
        let size_bytes = std::fs::metadata(&dest)
            .map(|m| m.len() as i64)
            .unwrap_or(0);
        let file_path = dest.to_string_lossy().into_owned();
        conn.execute(
            "INSERT INTO task_attachments (id, task_id, file_name, file_path, size_bytes, created_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![id, task_id, file_name, file_path, size_bytes, now_ts()],
        )
        .map_err(|e| format!("保存附件记录失败: {e}"))?;
        record_op(
            conn,
            task_id,
            "attachment_add",
            &format!("添加附件：{file_name}"),
        )?;
        added.push(get_attachment(conn, &id)?);
    }
    Ok(added)
}

/// 仅删除存储在任务附件目录下的副本，绝不触碰用户原始文件。
pub(crate) fn remove_managed_file(base: &Path, task_id: &str, stored: &str) {
    if let Some(path) = managed_path(base, task_id, stored) {
        let _ = std::fs::remove_file(&path);
        // 仅在任务附件目录已清空时删除该子目录，不影响其他文件。
        if let Some(dir) = path.parent() {
            let _ = std::fs::remove_dir(dir);
        }
    }
}

pub(crate) fn remove_stored_files(task_id: &str, file_paths: &[String]) {
    let base = attachments_root();
    for file_path in file_paths {
        remove_managed_file(&base, task_id, file_path);
    }
}

fn attachments_root() -> PathBuf {
    crate::commands::config::get_data_dir()
        .join("tasks")
        .join("attachments")
}

#[tauri::command]
pub fn tasks_add_attachments(
    task_id: String,
    paths: Vec<String>,
) -> Result<Vec<TaskAttachment>, String> {
    if paths.is_empty() {
        return Ok(Vec::new());
    }
    let base = attachments_root();
    with_copy_cleanup(|files| {
        with_transaction(|c| add_attachments_from(c, &task_id, &base, &paths, files))
    })
}

#[tauri::command]
pub fn tasks_remove_attachment(id: String) -> Result<(), String> {
    let removed = with_transaction(|conn| {
        let old = get_attachment(conn, &id)?;
        conn.execute("DELETE FROM task_attachments WHERE id = ?1", [&id])
            .map_err(|e| e.to_string())?;
        record_op(
            conn,
            &old.task_id,
            "attachment_remove",
            &format!("移除附件：{}", old.file_name),
        )?;
        Ok(old)
    })?;
    remove_managed_file(&attachments_root(), &removed.task_id, &removed.file_path);
    Ok(())
}

/// 按附件 ID 读取并把 `file_path` 解析为当前附件存储目录中的副本位置。
fn resolved_attachment(conn: &Connection, id: &str) -> Result<TaskAttachment, String> {
    let base = attachments_root();
    let mut item = get_attachment(conn, id)?;
    item.file_path = resolve_path(&base, &item.task_id, &item.file_path);
    Ok(item)
}

fn checked_copy_path(id: &str) -> Result<PathBuf, String> {
    let item = with_conn(|conn| resolved_attachment(conn, id))?;
    let path = PathBuf::from(&item.file_path);
    if !path.is_file() {
        return Err(format!("附件副本不存在或已被移动：{}", item.file_path));
    }
    Ok(path)
}

/// 用 Win32 ShellExecute 原生打开附件副本，绕开 `plugin-opener` 未配置路径 scope 导致的拦截。
#[tauri::command]
pub fn tasks_open_attachment(id: String) -> Result<(), String> {
    let path = checked_copy_path(&id)?;
    let path_str = path.to_string_lossy().to_string();
    crate::commands::launcher::windows::shell_execute("open", &path_str, "", None)
}

/// 在资源管理器中定位并选中附件副本文件，方便确认副本就在软件数据目录下。
#[tauri::command]
pub fn tasks_reveal_attachment(id: String) -> Result<(), String> {
    let path = checked_copy_path(&id)?;
    #[cfg(windows)]
    {
        use crate::commands::launcher::windows::CommandExtDetached;
        use std::os::windows::process::CommandExt;
        let raw = path
            .canonicalize()
            .map(|c| c.to_string_lossy().into_owned())
            .unwrap_or_else(|_| path.to_string_lossy().into_owned());
        let clean = raw.strip_prefix(r"\\?\").unwrap_or(&raw).to_string();
        let param = format!("/select,{clean}");
        std::process::Command::new("explorer.exe")
            .raw_arg(param)
            .creation_flags_detached()
            .spawn()
            .map_err(|e| format!("打开资源管理器失败: {e}"))?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let parent = path
            .parent()
            .map(|d| d.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.to_string_lossy().into_owned());
        crate::commands::launcher::windows::shell_execute("open", &parent, "", None)
    }
}
