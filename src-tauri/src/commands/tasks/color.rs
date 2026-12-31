use rusqlite::{params, Connection};

use super::commands::get_task;
use super::db::now_ts;
use super::logs::record_op;
use super::models::TaskItem;

/// 规范化任务背景色：只接受 #rgb / #rrggbb，统一小写；空值视为不设背景色。
pub fn normalize_color(value: Option<String>) -> Result<Option<String>, String> {
    let Some(raw) = value
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
    else {
        return Ok(None);
    };
    let body = raw
        .strip_prefix('#')
        .ok_or_else(|| "背景色格式无效，应为 #rrggbb".to_string())?;
    if !(body.len() == 3 || body.len() == 6) || !body.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("背景色格式无效，应为 #rrggbb".into());
    }
    Ok(Some(format!("#{}", body.to_ascii_lowercase())))
}

pub(crate) fn recolor_task(
    conn: &Connection,
    id: &str,
    color: Option<String>,
) -> Result<TaskItem, String> {
    let old = get_task(conn, id)?;
    let next = normalize_color(color)?;
    if old.color == next {
        return Ok(old);
    }
    conn.execute(
        "UPDATE tasks SET color = ?1, updated_at = ?2 WHERE id = ?3",
        params![next, now_ts(), id],
    )
    .map_err(|e| e.to_string())?;
    record_op(
        conn,
        id,
        "color",
        &format!(
            "背景色：{} → {}",
            old.color.as_deref().unwrap_or("无"),
            next.as_deref().unwrap_or("无")
        ),
    )?;
    get_task(conn, id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::tasks::commands::insert_task;
    use crate::commands::tasks::db::init_schema;
    use crate::commands::tasks::models::CreateTaskInput;

    #[test]
    fn normalize_color_accepts_short_and_long_hex_only() {
        assert_eq!(normalize_color(None).unwrap(), None);
        assert_eq!(normalize_color(Some("  ".into())).unwrap(), None);
        assert_eq!(
            normalize_color(Some("#ABC".into())).unwrap(),
            Some("#abc".into())
        );
        assert_eq!(
            normalize_color(Some(" #38BDF8 ".into())).unwrap(),
            Some("#38bdf8".into())
        );
        assert!(normalize_color(Some("red".into())).is_err());
        assert!(normalize_color(Some("#12345".into())).is_err());
        assert!(normalize_color(Some("#gggggg".into())).is_err());
    }

    #[test]
    fn recolor_task_persists_and_logs() {
        let conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        let task = insert_task(
            &conn,
            &CreateTaskInput {
                title: "涂色任务".into(),
                parent_id: None,
                scheduled_date: None,
            },
        )
        .unwrap();
        assert_eq!(task.color, None);

        let colored = recolor_task(&conn, &task.id, Some("#34D399".into())).unwrap();
        assert_eq!(colored.color.as_deref(), Some("#34d399"));

        let cleared = recolor_task(&conn, &task.id, None).unwrap();
        assert_eq!(cleared.color, None);

        let logs = crate::commands::tasks::logs::list_ops(&conn, &task.id, 20).unwrap();
        assert_eq!(logs.iter().filter(|l| l.action == "color").count(), 2);
    }
}
