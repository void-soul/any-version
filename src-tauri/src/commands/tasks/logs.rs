use rusqlite::{params, Connection};

use super::db::{new_id, now_ts};
use super::models::TaskOperationLog;

/// 截断摘要，避免把长备注全文写进操作日志标题。
pub fn excerpt(text: &str, max_chars: usize) -> String {
    let compact = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = compact.chars();
    let head: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{head}…")
    } else {
        head
    }
}

pub fn record_op(
    conn: &Connection,
    task_id: &str,
    action: &str,
    detail: &str,
) -> Result<(), String> {
    conn.execute(
        "INSERT INTO task_operation_logs (id, task_id, action, detail, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![new_id("op"), task_id, action, detail, now_ts()],
    )
    .map_err(|e| format!("写入操作日志失败: {e}"))?;
    Ok(())
}

pub fn list_ops(
    conn: &Connection,
    task_id: &str,
    limit: i64,
) -> Result<Vec<TaskOperationLog>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, task_id, action, detail, created_at FROM task_operation_logs \
             WHERE task_id = ?1 ORDER BY created_at DESC, rowid DESC LIMIT ?2",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![task_id, limit], |row| {
            Ok(TaskOperationLog {
                id: row.get(0)?,
                task_id: row.get(1)?,
                action: row.get(2)?,
                detail: row.get(3)?,
                created_at: row.get(4)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())
}
