use rusqlite::{params, Connection};

use super::commands::get_task;
use super::db::{new_id, now_ts, with_transaction};
use super::logs::record_op;
use super::models::{ContactRole, TaskContact};

const CONTACT_SELECT: &str =
    "SELECT id, task_id, role, name, remark, created_at FROM task_contacts";

fn map_contact(row: &rusqlite::Row<'_>) -> rusqlite::Result<TaskContact> {
    let role: String = row.get(2)?;
    Ok(TaskContact {
        id: row.get(0)?,
        task_id: row.get(1)?,
        role: ContactRole::parse(&role).unwrap_or(ContactRole::Contact),
        name: row.get(3)?,
        remark: row.get(4)?,
        created_at: row.get(5)?,
    })
}

fn get_contact(conn: &Connection, id: &str) -> Result<TaskContact, String> {
    conn.query_row(
        &format!("{CONTACT_SELECT} WHERE id = ?1"),
        [id],
        map_contact,
    )
    .map_err(|e| match e {
        rusqlite::Error::QueryReturnedNoRows => "联系人不存在或已被移除".to_string(),
        other => other.to_string(),
    })
}

pub(crate) fn list_contacts(conn: &Connection, task_id: &str) -> Result<Vec<TaskContact>, String> {
    let mut stmt = conn
        .prepare(&format!(
            "{CONTACT_SELECT} WHERE task_id = ?1 ORDER BY sort_order ASC, created_at ASC"
        ))
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([task_id], map_contact)
        .map_err(|e| e.to_string())?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())
}

pub(crate) fn add_contact(
    conn: &Connection,
    task_id: &str,
    role: ContactRole,
    name: &str,
    remark: Option<String>,
) -> Result<TaskContact, String> {
    get_task(conn, task_id)?;
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("姓名不能为空".into());
    }
    let remark_text = remark.unwrap_or_default().trim().to_string();
    let id = new_id("contact");
    let sort_order: i64 = conn
        .query_row(
            "SELECT COALESCE(MAX(sort_order), -1) + 1 FROM task_contacts WHERE task_id = ?1",
            [task_id],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO task_contacts (id, task_id, role, name, remark, sort_order, created_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            id,
            task_id,
            role.as_str(),
            trimmed,
            remark_text,
            sort_order,
            now_ts()
        ],
    )
    .map_err(|e| format!("保存联系人失败: {e}"))?;
    let extra = if remark_text.is_empty() {
        String::new()
    } else {
        format!("（{remark_text}）")
    };
    record_op(
        conn,
        task_id,
        "contact_add",
        &format!("添加{}：{trimmed}{extra}", role.label()),
    )?;
    get_contact(conn, &id)
}

#[tauri::command]
pub fn tasks_add_contact(
    task_id: String,
    role: String,
    name: String,
    remark: Option<String>,
) -> Result<TaskContact, String> {
    let parsed = ContactRole::parse(&role)?;
    with_transaction(|conn| add_contact(conn, &task_id, parsed, &name, remark))
}

#[tauri::command]
pub fn tasks_remove_contact(id: String) -> Result<(), String> {
    with_transaction(|conn| {
        let old = get_contact(conn, &id)?;
        conn.execute("DELETE FROM task_contacts WHERE id = ?1", [&id])
            .map_err(|e| e.to_string())?;
        record_op(
            conn,
            &old.task_id,
            "contact_remove",
            &format!("移除{}：{}", old.role.label(), old.name),
        )?;
        Ok(())
    })
}
