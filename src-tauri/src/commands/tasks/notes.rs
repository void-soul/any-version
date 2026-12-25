use rusqlite::{params, Connection};

use super::commands::get_task;
use super::db::{new_id, now_ts, today, with_transaction};
use super::logs::{excerpt, record_op};
use super::models::TaskNote;

const NOTE_SELECT: &str =
    "SELECT id, task_id, content, note_date, created_at, updated_at, is_milestone, is_key_point FROM task_notes";

fn map_note(row: &rusqlite::Row<'_>) -> rusqlite::Result<TaskNote> {
    Ok(TaskNote {
        id: row.get(0)?,
        task_id: row.get(1)?,
        content: row.get(2)?,
        note_date: row.get(3)?,
        created_at: row.get(4)?,
        updated_at: row.get(5)?,
        is_milestone: row.get::<_, i64>(6)? != 0,
        is_key_point: row.get::<_, i64>(7)? != 0,
    })
}

fn get_note(conn: &Connection, id: &str) -> Result<TaskNote, String> {
    conn.query_row(&format!("{NOTE_SELECT} WHERE id = ?1"), [id], map_note)
        .map_err(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => "日记不存在或已被删除".to_string(),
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
    add_note_with_flags(conn, task_id, content, note_date, false, false)
}

pub(crate) fn add_note_with_flags(
    conn: &Connection,
    task_id: &str,
    content: &str,
    note_date: Option<String>,
    is_milestone: bool,
    is_key_point: bool,
) -> Result<TaskNote, String> {
    get_task(conn, task_id)?;
    let text = content.trim();
    if text.is_empty() {
        return Err("日记内容不能为空".into());
    }
    let date = note_date
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(today);
    let id = new_id("note");
    let now = now_ts();
    conn.execute(
        "INSERT INTO task_notes (id, task_id, content, note_date, created_at, updated_at, is_milestone, is_key_point) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?5, ?6, ?7)",
        params![id, task_id, text, date, now, is_milestone, is_key_point],
    )
    .map_err(|e| format!("保存日记失败: {e}"))?;
    conn.execute(
        "UPDATE tasks SET updated_at = ?1 WHERE id = ?2",
        params![now, task_id],
    )
    .map_err(|e| e.to_string())?;
    record_op(
        conn,
        task_id,
        "note_add",
        &format!(
            "新增{}日记（{date}）：{}",
            tag_label(is_milestone, is_key_point),
            excerpt(text, 40)
        ),
    )?;
    get_note(conn, &id)
}

fn tag_label(milestone: bool, key_point: bool) -> String {
    match (milestone, key_point) {
        (true, true) => "「里程碑·关键点」".to_string(),
        (true, false) => "「里程碑」".to_string(),
        (false, true) => "「关键点」".to_string(),
        (false, false) => String::new(),
    }
}

pub(crate) fn update_note(
    conn: &Connection,
    id: &str,
    content: &str,
    note_date: Option<String>,
    is_milestone: Option<bool>,
    is_key_point: Option<bool>,
) -> Result<TaskNote, String> {
    let old = get_note(conn, id)?;
    let text = content.trim();
    if text.is_empty() {
        return Err("日记内容不能为空".into());
    }
    let date = note_date
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| old.note_date.clone());
    let milestone = is_milestone.unwrap_or(old.is_milestone);
    let key_point = is_key_point.unwrap_or(old.is_key_point);
    let now = now_ts();
    conn.execute(
        "UPDATE task_notes SET content = ?1, note_date = ?2, updated_at = ?3, is_milestone = ?4, is_key_point = ?5 WHERE id = ?6",
        params![text, date, now, milestone, key_point, id],
    )
    .map_err(|e| e.to_string())?;
    if text != old.content
        || date != old.note_date
        || milestone != old.is_milestone
        || key_point != old.is_key_point
    {
        record_op(
            conn,
            &old.task_id,
            "note_edit",
            &format!(
                "更新{}日记（{date}）：{}",
                tag_label(milestone, key_point),
                excerpt(text, 40)
            ),
        )?;
    }
    get_note(conn, id)
}

#[tauri::command]
pub fn tasks_add_note(
    task_id: String,
    content: String,
    note_date: Option<String>,
    is_milestone: Option<bool>,
    is_key_point: Option<bool>,
) -> Result<TaskNote, String> {
    with_transaction(|conn| {
        add_note_with_flags(
            conn,
            &task_id,
            &content,
            note_date,
            is_milestone.unwrap_or(false),
            is_key_point.unwrap_or(false),
        )
    })
}

#[tauri::command]
pub fn tasks_update_note(
    id: String,
    content: String,
    note_date: Option<String>,
    is_milestone: Option<bool>,
    is_key_point: Option<bool>,
) -> Result<TaskNote, String> {
    with_transaction(|conn| update_note(conn, &id, &content, note_date, is_milestone, is_key_point))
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
            &format!("删除日记：{}", excerpt(&old.content, 40)),
        )?;
        Ok(())
    })
}
