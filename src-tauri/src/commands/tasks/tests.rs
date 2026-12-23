use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::Connection;

use super::{attachments, commands, contacts, db, models::*, notes};

fn setup() -> Connection {
    let conn = Connection::open_in_memory().unwrap();
    db::init_schema(&conn).unwrap();
    conn
}

fn temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "any-version-task-{tag}-{}-{nanos}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn legacy_db_is_rebuilt_without_migrating_old_columns() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE tasks (id TEXT PRIMARY KEY, title TEXT NOT NULL, progress INTEGER NOT NULL DEFAULT 0, description TEXT NOT NULL DEFAULT '');
         INSERT INTO tasks (id, title, progress) VALUES ('old1', '旧任务', 50);
         PRAGMA user_version = 1;",
    )
    .unwrap();

    db::init_schema(&conn).unwrap();
    let version: i64 = conn
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap();
    assert_eq!(version, db::SCHEMA_VERSION);
    assert_eq!(commands::list_all(&conn).unwrap().len(), 0);

    let cols: Vec<String> = conn
        .prepare("PRAGMA table_info(tasks)")
        .unwrap()
        .query_map([], |r| r.get::<_, String>(1))
        .unwrap()
        .collect::<rusqlite::Result<Vec<_>>>()
        .unwrap();
    assert!(cols.contains(&"parent_id".to_string()));
    assert!(!cols.contains(&"progress".to_string()));

    // 幂等：再次执行不丢新数据。
    commands::insert_task(
        &conn,
        &CreateTaskInput {
            title: "新任务".into(),
            parent_id: None,
            scheduled_date: None,
        },
    )
    .unwrap();
    db::init_schema(&conn).unwrap();
    assert_eq!(commands::list_all(&conn).unwrap().len(), 1);
}

#[test]
fn three_status_flow_updates_completed_at_and_logs() {
    let conn = setup();
    let task = commands::insert_task(
        &conn,
        &CreateTaskInput {
            title: "一句话任务".into(),
            parent_id: None,
            scheduled_date: Some("2026-12-25".into()),
        },
    )
    .unwrap();
    assert_eq!(task.status, TaskStatus::NotStarted);

    let done = commands::change_status(&conn, &task.id, TaskStatus::Completed).unwrap();
    assert_eq!(done.status, TaskStatus::Completed);
    assert!(done.completed_at.is_some());

    let archived = commands::change_status(&conn, &task.id, TaskStatus::Archived).unwrap();
    assert_eq!(archived.status, TaskStatus::Archived);
    assert!(archived.completed_at.is_none());

    assert!(TaskStatus::parse("in_progress").is_err());
    let detail = commands::get_detail(&conn, &task.id).unwrap();
    let changes = detail
        .logs
        .iter()
        .filter(|l| l.action == "status_change")
        .count();
    assert_eq!(changes, 2);
}

#[test]
fn reparent_rejects_cycles_and_delete_promotes_children() {
    let conn = setup();
    let root = commands::insert_task(
        &conn,
        &CreateTaskInput {
            title: "父".into(),
            parent_id: None,
            scheduled_date: None,
        },
    )
    .unwrap();
    let child = commands::insert_task(
        &conn,
        &CreateTaskInput {
            title: "子".into(),
            parent_id: Some(root.id.clone()),
            scheduled_date: None,
        },
    )
    .unwrap();
    let grand = commands::insert_task(
        &conn,
        &CreateTaskInput {
            title: "孙".into(),
            parent_id: Some(child.id.clone()),
            scheduled_date: None,
        },
    )
    .unwrap();

    assert!(commands::reparent_task(&conn, &root.id, Some(root.id.clone())).is_err());
    assert!(commands::reparent_task(&conn, &root.id, Some(grand.id.clone())).is_err());
    assert!(commands::reparent_task(&conn, &root.id, Some("missing".into())).is_err());

    let moved = commands::reparent_task(&conn, &grand.id, Some(root.id.clone())).unwrap();
    assert_eq!(moved.parent_id.as_deref(), Some(root.id.as_str()));

    // 外键 ON DELETE SET NULL：删除父任务后子任务提升为顶层。
    conn.execute("DELETE FROM tasks WHERE id = ?1", [&root.id])
        .unwrap();
    let after = commands::get_task(&conn, &child.id).unwrap();
    assert_eq!(after.parent_id, None);
}

#[test]
fn notes_and_contacts_manage_multiple_entries_with_operation_logs() {
    let conn = setup();
    let task = commands::insert_task(
        &conn,
        &CreateTaskInput {
            title: "协调上线".into(),
            parent_id: None,
            scheduled_date: None,
        },
    )
    .unwrap();

    let n1 = notes::add_note(&conn, &task.id, "第一天：对接接口", None).unwrap();
    notes::add_note(
        &conn,
        &task.id,
        "第二天：联调通过",
        Some("2026-12-23".into()),
    )
    .unwrap();
    assert!(notes::add_note(&conn, &task.id, "   ", None).is_err());
    let detail = commands::get_detail(&conn, &task.id).unwrap();
    assert_eq!(detail.notes.len(), 2);
    assert_eq!(detail.notes[0].content, "第二天：联调通过");
    assert_eq!(detail.notes[0].note_date, "2026-12-23");

    conn.execute("DELETE FROM task_notes WHERE id = ?1", [&n1.id])
        .unwrap();

    contacts::add_contact(
        &conn,
        &task.id,
        ContactRole::Owner,
        "张三",
        Some("后端".into()),
    )
    .unwrap();
    contacts::add_contact(&conn, &task.id, ContactRole::Contact, "李四", None).unwrap();
    assert!(ContactRole::parse("other").is_err());

    let detail = commands::get_detail(&conn, &task.id).unwrap();
    assert_eq!(detail.contacts.len(), 2);
    assert!(detail.logs.iter().any(|l| l.action == "note_add"));
    assert!(detail.logs.iter().any(|l| l.action == "contact_add"));
}

#[test]
fn attachments_are_copied_and_cascade_cleaned_with_task() {
    let conn = setup();
    let task = commands::insert_task(
        &conn,
        &CreateTaskInput {
            title: "带附件任务".into(),
            parent_id: None,
            scheduled_date: None,
        },
    )
    .unwrap();
    let root = temp_dir("att");
    let src_dir = root.join("src");
    std::fs::create_dir_all(&src_dir).unwrap();
    let src_file = src_dir.join("说明文档.txt");
    std::fs::write(&src_file, b"hello task").unwrap();

    let base = root.join("attachments");
    let added = attachments::add_attachments_from(
        &conn,
        &task.id,
        &base,
        &[src_file.to_string_lossy().into_owned()],
    )
    .unwrap();
    assert_eq!(added.len(), 1);
    assert_eq!(added[0].file_name, "说明文档.txt");
    assert!(std::path::Path::new(&added[0].file_path).is_file());
    assert_ne!(added[0].file_path, src_file.to_string_lossy().as_ref());

    // 删除任务时级联清理附件记录，且原始文件不受影响。
    conn.execute("DELETE FROM tasks WHERE id = ?1", [&task.id])
        .unwrap();
    assert!(attachments::list_attachments(&conn, &task.id)
        .unwrap()
        .is_empty());
    assert!(src_file.is_file());

    std::fs::remove_dir_all(&root).ok();
}
