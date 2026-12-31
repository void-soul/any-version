use rusqlite::{params, Connection};

use super::attachments::{list_attachments, remove_stored_files};
use super::contacts::list_contacts;
use super::db::{init_db, new_id, now_ts, with_conn, with_transaction};
use super::logs::{excerpt, list_ops, record_op};
use super::models::*;
use super::notes::list_notes;

const TASK_SELECT: &str = "SELECT id, title, status, parent_id, scheduled_date, sort_order, created_at, updated_at, completed_at, (SELECT COUNT(*) FROM task_notes WHERE task_id = tasks.id), (SELECT COUNT(*) FROM task_notes WHERE task_id = tasks.id AND is_milestone = 1), color FROM tasks";
const TASK_BY_ID_SQL: &str = "SELECT id, title, status, parent_id, scheduled_date, sort_order, created_at, updated_at, completed_at, (SELECT COUNT(*) FROM task_notes WHERE task_id = tasks.id), (SELECT COUNT(*) FROM task_notes WHERE task_id = tasks.id AND is_milestone = 1), color FROM tasks WHERE id = ?1";

pub(crate) fn map_task(row: &rusqlite::Row<'_>) -> rusqlite::Result<TaskItem> {
    let status: String = row.get(2)?;
    Ok(TaskItem {
        id: row.get(0)?,
        title: row.get(1)?,
        status: TaskStatus::from_db(&status),
        parent_id: row.get(3)?,
        scheduled_date: row.get(4)?,
        sort_order: row.get(5)?,
        created_at: row.get(6)?,
        updated_at: row.get(7)?,
        completed_at: row.get(8)?,
        note_count: row.get(9)?,
        milestone_count: row.get(10)?,
        color: row.get(11)?,
    })
}

pub(crate) fn get_task(conn: &Connection, id: &str) -> Result<TaskItem, String> {
    conn.query_row(TASK_BY_ID_SQL, [id], map_task)
        .map_err(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => "任务不存在或已被删除".to_string(),
            other => other.to_string(),
        })
}

pub(crate) fn list_all(conn: &Connection) -> Result<Vec<TaskItem>, String> {
    let mut stmt = conn
        .prepare(&format!(
            "{TASK_SELECT} ORDER BY sort_order ASC, created_at ASC"
        ))
        .map_err(|e| e.to_string())?;
    let rows = stmt.query_map([], map_task).map_err(|e| e.to_string())?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())
}

fn normalize_opt(value: Option<String>) -> Option<String> {
    value
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// 校验父任务合法性（存在、非自身、无循环），返回规范化后的 parent_id。
fn validate_parent(
    conn: &Connection,
    self_id: Option<&str>,
    parent_id: Option<&str>,
) -> Result<Option<String>, String> {
    let Some(pid) = parent_id.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    if self_id == Some(pid) {
        return Err("父任务不能是任务自身".into());
    }
    let mut cursor = Some(pid.to_string());
    let mut depth = 0;
    while let Some(current) = cursor.take() {
        if self_id == Some(current.as_str()) {
            return Err("不能选择自己的子任务作为父任务（循环父子关系）".into());
        }
        let next: Option<String> = conn
            .query_row(
                "SELECT parent_id FROM tasks WHERE id = ?1",
                [&current],
                |r| r.get(0),
            )
            .map_err(|e| match e {
                rusqlite::Error::QueryReturnedNoRows => "所选父任务不存在".to_string(),
                other => other.to_string(),
            })?;
        depth += 1;
        if depth > 10000 {
            return Err("父任务层级异常".into());
        }
        cursor = next;
    }
    Ok(Some(pid.to_string()))
}

fn next_sort_order(conn: &Connection, parent_id: Option<&str>) -> Result<i64, String> {
    conn.query_row(
        "SELECT COALESCE(MAX(sort_order), -1) + 1 FROM tasks WHERE parent_id IS ?1",
        [parent_id],
        |r| r.get(0),
    )
    .map_err(|e| e.to_string())
}

fn parent_label(conn: &Connection, parent_id: Option<&str>) -> String {
    match parent_id {
        None => "顶层".into(),
        Some(id) => get_task(conn, id)
            .map(|t| excerpt(&t.title, 20))
            .unwrap_or_else(|_| "顶层".into()),
    }
}

pub(crate) fn insert_task(conn: &Connection, input: &CreateTaskInput) -> Result<TaskItem, String> {
    let title = input.title.trim();
    if title.is_empty() {
        return Err("任务标题不能为空".into());
    }
    let parent_id = validate_parent(conn, None, input.parent_id.as_deref())?;
    let date = normalize_opt(input.scheduled_date.clone());
    let sort_order = next_sort_order(conn, parent_id.as_deref())?;
    let id = new_id("task");
    let now = now_ts();
    conn.execute(
        "INSERT INTO tasks (id, title, status, parent_id, scheduled_date, sort_order, created_at, updated_at) \
         VALUES (?1, ?2, 'not_started', ?3, ?4, ?5, ?6, ?6)",
        params![id, title, parent_id, date, sort_order, now],
    )
    .map_err(|e| format!("创建任务失败: {e}"))?;
    record_op(conn, &id, "create", "创建任务")?;
    get_task(conn, &id)
}

pub(crate) fn rename_task(conn: &Connection, id: &str, title: &str) -> Result<TaskItem, String> {
    let trimmed = title.trim();
    if trimmed.is_empty() {
        return Err("任务标题不能为空".into());
    }
    let old = get_task(conn, id)?;
    if old.title == trimmed {
        return Ok(old);
    }
    conn.execute(
        "UPDATE tasks SET title = ?1, updated_at = ?2 WHERE id = ?3",
        params![trimmed, now_ts(), id],
    )
    .map_err(|e| e.to_string())?;
    record_op(
        conn,
        id,
        "rename",
        &format!(
            "修改标题：{} → {}",
            excerpt(&old.title, 30),
            excerpt(trimmed, 30)
        ),
    )?;
    get_task(conn, id)
}

pub(crate) fn change_status(
    conn: &Connection,
    id: &str,
    status: TaskStatus,
) -> Result<TaskItem, String> {
    let old = get_task(conn, id)?;
    if old.status == status {
        return Ok(old);
    }
    let now = now_ts();
    let completed_at = if status == TaskStatus::Completed {
        Some(now.clone())
    } else {
        None
    };
    conn.execute(
        "UPDATE tasks SET status = ?1, updated_at = ?2, completed_at = ?3 WHERE id = ?4",
        params![status.as_str(), now, completed_at, id],
    )
    .map_err(|e| e.to_string())?;
    record_op(
        conn,
        id,
        "status_change",
        &format!("状态：{} → {}", old.status.label(), status.label()),
    )?;
    get_task(conn, id)
}

pub(crate) fn reparent_task(
    conn: &Connection,
    id: &str,
    parent_id: Option<String>,
) -> Result<TaskItem, String> {
    let old = get_task(conn, id)?;
    let new_parent = validate_parent(conn, Some(id), parent_id.as_deref())?;
    if old.parent_id == new_parent {
        return Ok(old);
    }
    let sort_order = next_sort_order(conn, new_parent.as_deref())?;
    conn.execute(
        "UPDATE tasks SET parent_id = ?1, sort_order = ?2, updated_at = ?3 WHERE id = ?4",
        params![new_parent, sort_order, now_ts(), id],
    )
    .map_err(|e| e.to_string())?;
    record_op(
        conn,
        id,
        "reparent",
        &format!(
            "父任务：{} → {}",
            parent_label(conn, old.parent_id.as_deref()),
            parent_label(conn, new_parent.as_deref())
        ),
    )?;
    get_task(conn, id)
}

pub(crate) fn reschedule_task(
    conn: &Connection,
    id: &str,
    scheduled_date: Option<String>,
) -> Result<TaskItem, String> {
    let old = get_task(conn, id)?;
    let date = normalize_opt(scheduled_date);
    if old.scheduled_date == date {
        return Ok(old);
    }
    conn.execute(
        "UPDATE tasks SET scheduled_date = ?1, updated_at = ?2 WHERE id = ?3",
        params![date, now_ts(), id],
    )
    .map_err(|e| e.to_string())?;
    record_op(
        conn,
        id,
        "schedule",
        &format!(
            "计划日期：{} → {}",
            old.scheduled_date.as_deref().unwrap_or("未排期"),
            date.as_deref().unwrap_or("未排期")
        ),
    )?;
    get_task(conn, id)
}

pub(crate) fn get_detail(conn: &Connection, id: &str) -> Result<TaskDetail, String> {
    Ok(TaskDetail {
        task: get_task(conn, id)?,
        notes: list_notes(conn, id)?,
        contacts: list_contacts(conn, id)?,
        steps: super::steps::list_steps(conn, id)?,
        attachments: list_attachments(conn, id)?,
        logs: list_ops(conn, id, 300)?,
    })
}

#[tauri::command]
pub fn tasks_init() -> Result<(), String> {
    init_db()
}

#[tauri::command]
pub fn tasks_list_all() -> Result<Vec<TaskItem>, String> {
    with_conn(|conn| list_all(conn))
}

#[tauri::command]
pub fn tasks_get_detail(id: String) -> Result<TaskDetail, String> {
    with_conn(|conn| get_detail(conn, &id))
}

#[tauri::command]
pub fn tasks_create(input: CreateTaskInput) -> Result<TaskItem, String> {
    with_transaction(|conn| insert_task(conn, &input))
}

#[tauri::command]
pub fn tasks_update_title(id: String, title: String) -> Result<TaskItem, String> {
    with_transaction(|conn| rename_task(conn, &id, &title))
}

#[tauri::command]
pub fn tasks_set_status(id: String, status: String) -> Result<TaskItem, String> {
    let parsed = TaskStatus::parse(&status)?;
    with_transaction(|conn| change_status(conn, &id, parsed))
}

#[tauri::command]
pub fn tasks_set_parent(id: String, parent_id: Option<String>) -> Result<TaskItem, String> {
    with_transaction(|conn| reparent_task(conn, &id, parent_id))
}

#[tauri::command]
pub fn tasks_set_date(id: String, scheduled_date: Option<String>) -> Result<TaskItem, String> {
    with_transaction(|conn| reschedule_task(conn, &id, scheduled_date))
}

#[tauri::command]
pub fn tasks_set_color(id: String, color: Option<String>) -> Result<TaskItem, String> {
    with_transaction(|conn| super::color::recolor_task(conn, &id, color))
}

#[tauri::command]
pub fn tasks_reorder(parent_id: Option<String>, ids: Vec<String>) -> Result<(), String> {
    with_transaction(|conn| {
        let pid = normalize_opt(parent_id);
        for (index, id) in ids.iter().enumerate() {
            conn.execute(
                "UPDATE tasks SET sort_order = ?1 WHERE id = ?2 AND parent_id IS ?3",
                params![index as i64, id, pid],
            )
            .map_err(|e| e.to_string())?;
        }
        Ok(())
    })
}

#[tauri::command]
pub fn tasks_delete(id: String) -> Result<(), String> {
    let paths = with_transaction(|conn| {
        get_task(conn, &id)?;
        let mut stmt = conn
            .prepare("SELECT file_path FROM task_attachments WHERE task_id = ?1")
            .map_err(|e| e.to_string())?;
        let paths: Vec<String> = stmt
            .query_map([&id], |r| r.get(0))
            .map_err(|e| e.to_string())?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM tasks WHERE id = ?1", [&id])
            .map_err(|e| e.to_string())?;
        Ok(paths)
    })?;
    remove_stored_files(&id, &paths);
    Ok(())
}
