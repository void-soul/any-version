use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::Connection;

use super::{attachments, commands, contacts, db, models::*, notes, steps};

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
        &mut Vec::new(),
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

fn task_with_source(conn: &Connection, tag: &str) -> (String, PathBuf, String) {
    let task = commands::insert_task(
        conn,
        &CreateTaskInput {
            title: "附件任务".into(),
            parent_id: None,
            scheduled_date: None,
        },
    )
    .unwrap();
    let root = temp_dir(tag);
    let src = root.join("a.txt");
    std::fs::write(&src, b"content").unwrap();
    (task.id, root, src.to_string_lossy().into_owned())
}

#[test]
fn attachments_follow_the_data_directory_after_migration() {
    let conn = setup();
    let (task_id, root, src) = task_with_source(&conn, "move");
    let (old_base, new_base) = (root.join("old"), root.join("new"));
    let added =
        attachments::add_attachments_from(&conn, &task_id, &old_base, &[src], &mut Vec::new())
            .unwrap();
    let old_file = PathBuf::from(&added[0].file_path);
    let new_file = new_base.join(&task_id).join(old_file.file_name().unwrap());
    let listed = || {
        let items = attachments::list_attachments_in(&conn, &task_id, &new_base).unwrap();
        PathBuf::from(&items[0].file_path)
    };

    // 新目录里还没有副本：沿用仍然有效的旧路径。
    assert_eq!(listed(), old_file);

    // 迁移会复制文件并保留旧目录：此时应使用新目录，删除旧目录后依然有效。
    std::fs::create_dir_all(new_file.parent().unwrap()).unwrap();
    std::fs::copy(&old_file, &new_file).unwrap();
    assert_eq!(listed(), new_file);
    std::fs::remove_dir_all(&old_base).unwrap();
    assert_eq!(listed(), new_file);

    // 记录里仍是旧路径，移除附件时也要清理新目录中的副本。
    attachments::remove_managed_file(&new_base, &task_id, &added[0].file_path);
    assert!(!new_file.exists());

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn failed_batch_removes_only_its_own_copies() {
    let conn = setup();
    let (task_id, root, src) = task_with_source(&conn, "partial");
    let base = root.join("attachments");
    let missing = root.join("missing.txt").to_string_lossy().into_owned();
    let add = |paths: Vec<String>| {
        attachments::with_copy_cleanup(|copied| {
            attachments::add_attachments_from(&conn, &task_id, &base, &paths, copied)
        })
    };

    // 首批就失败：副本与新建的空目录都不留。
    assert!(add(vec![src.clone(), missing.clone()]).is_err());
    assert!(!base.join(&task_id).exists());

    // 已有附件时失败：原有附件与用户的源文件都不受影响。
    let kept = add(vec![src.clone()]).unwrap();
    assert!(add(vec![src.clone(), missing]).is_err());
    let files = std::fs::read_dir(base.join(&task_id)).unwrap().count();
    assert_eq!(files, 1);
    assert!(PathBuf::from(&kept[0].file_path).is_file());
    assert!(PathBuf::from(&src).is_file());

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn attachment_copy_opens_from_managed_dir_after_source_deleted() {
    let conn = setup();
    let (task_id, root, src) = task_with_source(&conn, "independent-copy");
    let base = root.join("attachments");

    let added = attachments::add_attachments_from(
        &conn,
        &task_id,
        &base,
        &[src.clone()],
        &mut Vec::new(),
    )
    .unwrap();
    let copy_path = PathBuf::from(&added[0].file_path);
    assert!(copy_path.is_file());

    // 删除源文件后，列表解析出的路径必须仍是数据目录中的独立副本，且内容不变。
    std::fs::remove_file(&src).unwrap();
    assert!(!std::path::Path::new(&src).exists());

    let items = attachments::list_attachments_in(&conn, &task_id, &base).unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(PathBuf::from(&items[0].file_path), copy_path);
    assert_eq!(std::fs::read(&items[0].file_path).unwrap(), b"content");

    // 清理最后一个副本后，空任务目录也一并移除。
    attachments::remove_managed_file(&base, &task_id, &items[0].file_path);
    assert!(!base.join(&task_id).exists());

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn note_count_is_aggregated_in_list_and_item_queries() {
    let conn = setup();
    let parent = commands::insert_task(
        &conn,
        &CreateTaskInput {
            title: "父任务".into(),
            parent_id: None,
            scheduled_date: None,
        },
    )
    .unwrap();
    let child = commands::insert_task(
        &conn,
        &CreateTaskInput {
            title: "子任务".into(),
            parent_id: Some(parent.id.clone()),
            scheduled_date: None,
        },
    )
    .unwrap();
    assert_eq!(parent.note_count, 0);

    let n1 = notes::add_note(&conn, &parent.id, "第一条备注", None).unwrap();
    let _n2 = notes::add_note(&conn, &parent.id, "第二条备注", None).unwrap();
    notes::add_note(&conn, &child.id, "子任务备注", None).unwrap();

    assert_eq!(commands::get_task(&conn, &parent.id).unwrap().note_count, 2);
    assert_eq!(
        commands::get_detail(&conn, &parent.id).unwrap().task.note_count,
        2
    );

    let counts: std::collections::HashMap<String, i64> = commands::list_all(&conn)
        .unwrap()
        .into_iter()
        .map(|t| (t.id, t.note_count))
        .collect();
    assert_eq!(counts.get(&parent.id), Some(&2));
    assert_eq!(counts.get(&child.id), Some(&1));

    conn.execute("DELETE FROM task_notes WHERE id = ?1", [&n1.id])
        .unwrap();
    let updated = commands::change_status(&conn, &parent.id, TaskStatus::Completed).unwrap();
    assert_eq!(updated.note_count, 1);

    let json = serde_json::to_value(&updated).unwrap();
    assert_eq!(json.get("noteCount").and_then(|v| v.as_i64()), Some(1));
}

#[test]
fn diary_flags_and_v2_in_place_upgrade_keep_existing_rows() {
    let legacy = Connection::open_in_memory().unwrap();
    legacy
        .execute_batch(
            "PRAGMA user_version = 2;
             CREATE TABLE tasks (id TEXT PRIMARY KEY, title TEXT NOT NULL, status TEXT NOT NULL DEFAULT 'not_started', parent_id TEXT, scheduled_date TEXT, sort_order INTEGER NOT NULL DEFAULT 0, created_at TEXT NOT NULL, updated_at TEXT NOT NULL, completed_at TEXT);
             CREATE TABLE task_notes (id TEXT PRIMARY KEY, task_id TEXT NOT NULL, content TEXT NOT NULL, note_date TEXT NOT NULL, created_at TEXT NOT NULL, updated_at TEXT NOT NULL);
             INSERT INTO tasks (id, title, created_at, updated_at) VALUES ('t1', '保留任务', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z');
             INSERT INTO task_notes (id, task_id, content, note_date, created_at, updated_at) VALUES ('n1', 't1', '老日记', '2026-01-01', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z');",
        )
        .unwrap();
    db::init_schema(&legacy).unwrap();
    db::init_schema(&legacy).unwrap();
    let old_note = notes::list_notes(&legacy, "t1").unwrap();
    assert_eq!(old_note.len(), 1);
    assert_eq!(old_note[0].content, "老日记");
    assert!(!old_note[0].is_milestone && !old_note[0].is_key_point);
    assert_eq!(commands::list_all(&legacy).unwrap().len(), 1);

    let conn = setup();
    let task = commands::insert_task(
        &conn,
        &CreateTaskInput {
            title: "日记标记".into(),
            parent_id: None,
            scheduled_date: None,
        },
    )
    .unwrap();
    let m = notes::add_note_with_flags(&conn, &task.id, "上线里程碑", None, true, false).unwrap();
    notes::add_note_with_flags(&conn, &task.id, "关键决策", None, false, true).unwrap();
    notes::add_note_with_flags(&conn, &task.id, "双标签", None, true, true).unwrap();
    assert!(m.is_milestone && !m.is_key_point);

    let item = commands::get_task(&conn, &task.id).unwrap();
    assert_eq!(item.note_count, 3);
    assert_eq!(item.milestone_count, 2);

    let toggled = notes::update_note(&conn, &m.id, &m.content, None, Some(false), None).unwrap();
    assert!(!toggled.is_milestone);
    assert_eq!(commands::get_task(&conn, &task.id).unwrap().milestone_count, 1);

    let redated = notes::update_note(&conn, &m.id, "改后正文", Some("2026-06-01".into()), None, Some(true)).unwrap();
    assert_eq!(redated.note_date, "2026-06-01");
    assert!(redated.is_key_point);
}

#[test]
fn step_nodes_single_line_tree_cascade_pos_and_import() {
    let conn = setup();
    let task = commands::insert_task(
        &conn,
        &CreateTaskInput {
            title: "步骤画布".into(),
            parent_id: None,
            scheduled_date: None,
        },
    )
    .unwrap();

    let root_step = steps::add_step(&conn, &task.id, None, "  第一步\n换行  合并  ").unwrap();
    assert_eq!(root_step.text, "第一步 换行 合并");
    let child = steps::add_step(&conn, &task.id, Some(root_step.id.clone()), "子步骤").unwrap();
    let grand = steps::add_step(&conn, &task.id, Some(child.id.clone()), "孙步骤").unwrap();
    assert!(steps::add_step(&conn, &task.id, Some(root_step.id.clone()), "   ").is_err());

    assert_eq!(commands::get_detail(&conn, &task.id).unwrap().steps.len(), 3);
    steps::set_step_pos(&conn, &root_step.id, Some(120.5), Some(-30.0)).unwrap();
    let positioned = steps::list_steps(&conn, &task.id).unwrap();
    let p = positioned.iter().find(|s| s.id == root_step.id).unwrap();
    assert_eq!((p.pos_x, p.pos_y), (Some(120.5), Some(-30.0)));

    steps::reset_step_positions(&conn, &task.id).unwrap();
    assert!(steps::list_steps(&conn, &task.id).unwrap().iter().all(|s| s.pos_x.is_none()));

    steps::remove_step(&conn, &root_step.id).unwrap();
    let remaining = steps::list_steps(&conn, &task.id).unwrap();
    assert!(remaining.is_empty(), "子树应随根步骤一并删除: {remaining:?}");
    let _ = (child, grand);

    contacts::add_contact(&conn, &task.id, ContactRole::Owner, "张三", Some("后端".into())).unwrap();
    contacts::add_contact(&conn, &task.id, ContactRole::Contact, "李四", None).unwrap();
    let imported = steps::import_contacts_to_steps(&conn, &task.id).unwrap();
    assert_eq!(imported.len(), 2);
    assert!(imported.iter().any(|s| s.text == "负责人：张三（后端）"));
    assert!(imported.iter().any(|s| s.text == "要找的人：李四"));
    let again = steps::import_contacts_to_steps(&conn, &task.id).unwrap();
    assert_eq!(again.len(), 2, "已有步骤时不得重复导入");

    assert_eq!(commands::get_detail(&conn, &task.id).unwrap().steps.len(), 2);
}
