use rusqlite::{params, Connection};

use super::commands::get_task;
use super::db::{new_id, now_ts, today, with_transaction};
use super::logs::{excerpt, record_op};
use super::models::TaskNote;

const NOTE_SELECT: &str =
    "SELECT id, task_id, content, note_date, created_at, updated_at FROM task_notes";

fn map_note(row: &rusqlite::Row<'_>) -> rusqlite::Result<TaskNote> {
    Ok(TaskNote {
        id: row.get(0)?,
        task_id: row.get(1)?,
        content: row.get(2)?,
        note_date: row.get(3)?,
        created_at: row.get(4)?,
        updated_at: row.get(5)?,
    })
}

fn get_note(conn: &Connection, id: &str) -> Result<TaskNote, String> {
    conn.query_row(&format!("{NOTE_SELECT} WHERE id = ?1"), [id], map_note)
        .map_err(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => "备注不存在或已被删除".to_string(),
            other => other.to_string(),
        })
}

pub(crate) fn list_notes(conn: &Connection, task_id: &str) -> Result<Vec<TaskNote>, String> {
    let mut stmt = conn
        .prepare(&format!(
            "{NOTE_SELECT} WHERE task_id = ?1 ORDER BY created_at DESC, rowid DESC"
        ))
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([task_id], map_note)
        .map_err(|e| e.to_string())?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())
}

pub(crate) fn add_note(
    conn: &Connection,
    task_id: &str,
    content: &str,
    note_date: Option<String>,
) -> Result<TaskNote, String> {
    get_task(conn, task_id)?;
    let text = content.trim();
    if text.is_empty() {
        return Err("备注内容不能为空".into());
    }
    let date = note_date
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(today);
    let id = new_id("note");
    let now = now_ts();
    conn.execute(
        "INSERT INTO task_notes (id, task_id, content, note_date, created_at, updated_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
        params![id, task_id, text, date, now],
    )
    .map_err(|e| format!("保存备注失败: {e}"))?;
    conn.execute(
        "UPDATE tasks SET updated_at = ?1 WHERE id = ?2",
        params![now, task_id],
    )
    .map_err(|e| e.to_string())?;
    record_op(
        conn,
        task_id,
        "note_add",
        &format!("新增备注（{date}）：{}", excerpt(text, 40)),
    )?;
    get_note(conn, &id)
}

#[tauri::command]
pub fn tasks_add_note(
    task_id: String,
    content: String,
    note_date: Option<String>,
) -> Result<TaskNote, String> {
    with_transaction(|conn| add_note(conn, &task_id, &content, note_date))
}

#[tauri::command]
pub fn tasks_update_note(id: String, content: String) -> Result<TaskNote, String> {
    let text = content.trim().to_string();
    if text.is_empty() {
        return Err("备注内容不能为空".into());
    }
    with_transaction(|conn| {
        let old = get_note(conn, &id)?;
        conn.execute(
            "UPDATE task_notes SET content = ?1, updated_at = ?2 WHERE id = ?3",
            params![text, now_ts(), id],
        )
        .map_err(|e| e.to_string())?;
        record_op(
            conn,
            &old.task_id,
            "note_edit",
            &format!("修改备注：{}", excerpt(&text, 40)),
        )?;
        get_note(conn, &id)
    })
}

#[tauri::command]
pub fn tasks_delete_note(id: String) -> Result<(), String> {
    with_transaction(|conn| {
        let old = get_note(conn, &id)?;
        conn.execute("DELETE FROM task_notes WHERE id = ?1", [&id])
            .map_err(|e| e.to_string())?;
        record_op(
            conn,
            &old.task_id,
            "note_delete",
            &format!("删除备注：{}", excerpt(&old.content, 40)),
        )?;
        Ok(())
    })
}
