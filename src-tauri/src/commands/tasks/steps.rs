use rusqlite::{params, Connection};

use super::commands::get_task;
use super::contacts::list_contacts;
use super::db::{new_id, now_ts, with_conn, with_transaction};
use super::logs::{excerpt, record_op};
use super::models::TaskStep;

const STEP_MAX_CHARS: usize = 120;

const STEP_SELECT: &str =
    "SELECT id, task_id, parent_id, text, sort_order, pos_x, pos_y, created_at, updated_at FROM task_step_nodes";

fn map_step(row: &rusqlite::Row<'_>) -> rusqlite::Result<TaskStep> {
    Ok(TaskStep {
        id: row.get(0)?,
        task_id: row.get(1)?,
        parent_id: row.get(2)?,
        text: row.get(3)?,
        sort_order: row.get(4)?,
        pos_x: row.get(5)?,
        pos_y: row.get(6)?,
        created_at: row.get(7)?,
        updated_at: row.get(8)?,
    })
}

/// 每个步骤节点只能有一行字：把换行/制表等空白折叠成单个空格，去首尾空白并限制长度。
pub(crate) fn normalize_step_text(raw: &str) -> Result<String, String> {
    let collapsed = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let text: String = collapsed.chars().take(STEP_MAX_CHARS).collect();
    if text.is_empty() {
        return Err("步骤内容不能为空".into());
    }
    Ok(text)
}

fn get_step(conn: &Connection, id: &str) -> Result<TaskStep, String> {
    conn.query_row(&format!("{STEP_SELECT} WHERE id = ?1"), [id], map_step)
        .map_err(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => "步骤不存在或已被删除".to_string(),
            other => other.to_string(),
        })
}

pub(crate) fn list_steps(conn: &Connection, task_id: &str) -> Result<Vec<TaskStep>, String> {
    let mut stmt = conn
        .prepare(&format!(
            "{STEP_SELECT} WHERE task_id = ?1 ORDER BY sort_order ASC, created_at ASC"
        ))
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([task_id], map_step)
        .map_err(|e| e.to_string())?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())
}

fn validate_step_parent(
    conn: &Connection,
    task_id: &str,
    self_id: Option<&str>,
    parent_id: Option<&str>,
) -> Result<Option<String>, String> {
    let Some(pid) = parent_id.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    if self_id == Some(pid) {
        return Err("步骤不能挂在自己下面".into());
    }
    let mut cursor = Some(pid.to_string());
    let mut depth = 0;
    while let Some(current) = cursor.take() {
        if self_id == Some(current.as_str()) {
            return Err("不能把步骤移动到它自己的子步骤下".into());
        }
        let (owner_task, next): (String, Option<String>) = match conn.query_row(
            "SELECT task_id, parent_id FROM task_step_nodes WHERE id = ?1",
            [&current],
            |r| Ok((r.get(0)?, r.get(1)?)),
        ) {
            Ok(row) => row,
            Err(rusqlite::Error::QueryReturnedNoRows) => return Err("父步骤不存在".into()),
            Err(e) => return Err(e.to_string()),
        };
        if owner_task != task_id {
            return Err("父步骤不属于当前任务".into());
        }
        depth += 1;
        if depth > 10000 {
            return Err("步骤层级异常".into());
        }
        cursor = next;
    }
    Ok(Some(pid.to_string()))
}

pub(crate) fn add_step(
    conn: &Connection,
    task_id: &str,
    parent_id: Option<String>,
    text: &str,
) -> Result<TaskStep, String> {
    get_task(conn, task_id)?;
    let clean = normalize_step_text(text)?;
    let pid = validate_step_parent(conn, task_id, None, parent_id.as_deref())?;
    let id = new_id("step");
    let now = now_ts();
    let sort_order: i64 = conn
        .query_row(
            "SELECT COALESCE(MAX(sort_order), -1) + 1 FROM task_step_nodes WHERE task_id = ?1 AND parent_id IS ?2",
            params![task_id, pid],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO task_step_nodes (id, task_id, parent_id, text, sort_order, created_at, updated_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
        params![id, task_id, pid, clean, sort_order, now],
    )
    .map_err(|e| format!("保存步骤失败: {e}"))?;
    record_op(
        conn,
        task_id,
        "step_add",
        &format!("新增步骤：{}", excerpt(&clean, 40)),
    )?;
    get_step(conn, &id)
}

pub(crate) fn update_step_text(
    conn: &Connection,
    id: &str,
    text: &str,
) -> Result<TaskStep, String> {
    let old = get_step(conn, id)?;
    let clean = normalize_step_text(text)?;
    if old.text == clean {
        return Ok(old);
    }
    conn.execute(
        "UPDATE task_step_nodes SET text = ?1, updated_at = ?2 WHERE id = ?3",
        params![clean, now_ts(), id],
    )
    .map_err(|e| e.to_string())?;
    record_op(
        conn,
        &old.task_id,
        "step_edit",
        &format!(
            "修改步骤：{} → {}",
            excerpt(&old.text, 24),
            excerpt(&clean, 24)
        ),
    )?;
    get_step(conn, id)
}

pub(crate) fn set_step_pos(
    conn: &Connection,
    id: &str,
    x: Option<f64>,
    y: Option<f64>,
) -> Result<TaskStep, String> {
    get_step(conn, id)?;
    if x.is_some_and(|v| !v.is_finite()) || y.is_some_and(|v| !v.is_finite()) {
        return Err("步骤坐标无效".into());
    }
    conn.execute(
        "UPDATE task_step_nodes SET pos_x = ?1, pos_y = ?2 WHERE id = ?3",
        params![x, y, id],
    )
    .map_err(|e| e.to_string())?;
    get_step(conn, id)
}

pub(crate) fn reset_step_positions(
    conn: &Connection,
    task_id: &str,
) -> Result<Vec<TaskStep>, String> {
    conn.execute(
        "UPDATE task_step_nodes SET pos_x = NULL, pos_y = NULL WHERE task_id = ?1",
        [task_id],
    )
    .map_err(|e| e.to_string())?;
    list_steps(conn, task_id)
}

pub(crate) fn remove_step(conn: &Connection, id: &str) -> Result<(), String> {
    let old = get_step(conn, id)?;
    let mut stmt = conn
        .prepare(
            "WITH RECURSIVE sub(id) AS ( \
                SELECT id FROM task_step_nodes WHERE id = ?1 \
                UNION \
                SELECT n.id FROM task_step_nodes n JOIN sub s ON n.parent_id = s.id \
             ) SELECT id FROM sub",
        )
        .map_err(|e| e.to_string())?;
    let ids = stmt
        .query_map([&id], |r| r.get::<_, String>(0))
        .map_err(|e| e.to_string())?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())?;
    drop(stmt);
    // 后删的父节点可能已被外键级联删掉，统一收集后逐个删对不存在的 id 是幂等的。
    for sid in &ids {
        conn.execute("DELETE FROM task_step_nodes WHERE id = ?1", [sid])
            .map_err(|e| e.to_string())?;
    }
    record_op(
        conn,
        &old.task_id,
        "step_remove",
        &format!(
            "删除步骤（含 {} 个节点）：{}",
            ids.len(),
            excerpt(&old.text, 30)
        ),
    )?;
    Ok(())
}

/// 一次性把旧「谁负责 / 要找谁」联系人转为根节点下的一级步骤；已有步骤时直接返回不重复导入。
pub(crate) fn import_contacts_to_steps(
    conn: &Connection,
    task_id: &str,
) -> Result<Vec<TaskStep>, String> {
    get_task(conn, task_id)?;
    if !list_steps(conn, task_id)?.is_empty() {
        return list_steps(conn, task_id);
    }
    let legacy = list_contacts(conn, task_id)?;
    if legacy.is_empty() {
        return Ok(Vec::new());
    }
    for c in &legacy {
        let raw = if c.remark.trim().is_empty() {
            format!("{}：{}", c.role.label(), c.name)
        } else {
            format!("{}：{}（{}）", c.role.label(), c.name, c.remark.trim())
        };
        add_step(conn, task_id, None, &raw)?;
    }
    list_steps(conn, task_id)
}

#[tauri::command]
pub fn tasks_add_step(
    task_id: String,
    parent_id: Option<String>,
    text: String,
) -> Result<TaskStep, String> {
    with_transaction(|conn| add_step(conn, &task_id, parent_id, &text))
}

#[tauri::command]
pub fn tasks_update_step(id: String, text: String) -> Result<TaskStep, String> {
    with_transaction(|conn| update_step_text(conn, &id, &text))
}

#[tauri::command]
pub fn tasks_set_step_pos(id: String, x: Option<f64>, y: Option<f64>) -> Result<TaskStep, String> {
    with_conn(|conn| set_step_pos(conn, &id, x, y))
}

#[tauri::command]
pub fn tasks_reset_step_positions(task_id: String) -> Result<Vec<TaskStep>, String> {
    with_conn(|conn| reset_step_positions(conn, &task_id))
}

#[tauri::command]
pub fn tasks_remove_step(id: String) -> Result<(), String> {
    with_transaction(|conn| remove_step(conn, &id))
}

#[tauri::command]
pub fn tasks_import_contacts_to_steps(task_id: String) -> Result<Vec<TaskStep>, String> {
    with_transaction(|conn| import_contacts_to_steps(conn, &task_id))
}
