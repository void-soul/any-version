use super::{commands::*, db};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use std::sync::Mutex;

/// tasks 的测试共用一个全局 SQLite 连接，且 `failed_move_*` 会在该连接上
/// 创建 TEMP TRIGGER 注入故障。不加串行锁时并发跑会让另一个测试撞上
/// 「injected move failure」（AUDIT-041 测试隔离）。
static DB_TEST_LOCK: Mutex<()> = Mutex::new(());

fn db_guard() -> std::sync::MutexGuard<'static, ()> {
    DB_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

fn input<T: DeserializeOwned>(value: Value) -> T {
    serde_json::from_value(value).unwrap()
}

#[test]
fn burst_ids_are_unique_for_tasks_logs_and_references() {
    for prefix in ["task", "log", "ref", "mv", "sticker"] {
        let ids: std::collections::HashSet<_> = (0..4096).map(|_| db::new_id(prefix)).collect();
        assert_eq!(ids.len(), 4096, "duplicate {prefix} IDs");
    }
}

#[test]
fn commands_persist_reopen_and_preserve_parent_log_relationships() {
    let _guard = db_guard();
    let parent = tasks_create(input(json!({"title":"persistence parent"}))).unwrap();
    let child = tasks_create(input(json!({
        "title":"persistence child", "parentId":parent.id,
        "scheduledDate":"2026-11-03", "detail":"中文 **Markdown**"
    }))).unwrap();
    assert!(tasks_update(parent.id.clone(), input(json!({"parentId":child.id}))).is_err());
    let finished = tasks_set_progress(child.id.clone(), input(json!({
        "progress":100,"logContent":"done","minutesSpent":12,
        "references":[{"kind":"file","target":"fixture-a.md"},{"kind":"file","target":"fixture-b.md"}]
    }))).unwrap();
    assert!(finished.completed_at.is_some());
    db::init_db().unwrap(); // close the old connection and open the on-disk DB again
    let loaded = tasks_search("persistence child".into(), None).unwrap();
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].detail, "中文 **Markdown**");
    assert_eq!(loaded[0].progress, 100);
    assert_eq!(tasks_list_logs(child.id.clone()).unwrap()[0].references.len(), 2);
    assert_eq!(tasks_list_moves(child.id.clone()).unwrap().len(), 1);
    let reopened = tasks_update(child.id.clone(), input(json!({"progress":25,"scheduledDate":null}))).unwrap();
    assert!(reopened.completed_at.is_none());
    assert!(reopened.scheduled_date.is_none());
    tasks_set_archived(child.id.clone(), true).unwrap();
    assert!(tasks_search("persistence child".into(), None).unwrap().is_empty());
    assert_eq!(tasks_search("persistence child".into(), Some(true)).unwrap().len(), 1);
    tasks_delete(parent.id).unwrap();
    assert!(tasks_search("persistence child".into(), Some(true)).unwrap()[0].parent_id.is_none());
    tasks_delete(child.id.clone()).unwrap();
    assert!(tasks_list_logs(child.id.clone()).unwrap().is_empty());
    assert!(tasks_list_moves(child.id).unwrap().is_empty());
    db::with_conn(|conn| {
        let orphan_refs: i64 = conn.query_row(
            "SELECT COUNT(*) FROM task_log_references r LEFT JOIN task_logs l ON l.id=r.log_id WHERE l.id IS NULL",
            [], |row| row.get(0),
        ).map_err(|e| e.to_string())?;
        assert_eq!(orphan_refs, 0);
        Ok(())
    }).unwrap();
}

#[test]
fn failed_move_and_reference_writes_roll_back_the_whole_command() {
    let _guard = db_guard();
    let task = tasks_create(input(json!({"title":"rollback fixture","scheduledDate":"2026-11-01"}))).unwrap();
    db::with_conn(|conn| conn.execute_batch(
        "CREATE TEMP TRIGGER fail_move BEFORE INSERT ON task_moves BEGIN SELECT RAISE(FAIL, 'injected move failure'); END;"
    ).map_err(|e| e.to_string())).unwrap();
    assert!(tasks_set_progress(task.id.clone(), input(json!({"progress":100,"logContent":"must roll back"}))).is_err());
    let persisted = tasks_search("rollback fixture".into(), None).unwrap();
    assert_eq!(persisted[0].progress, 0);
    assert!(persisted[0].completed_at.is_none());
    assert!(tasks_list_logs(task.id.clone()).unwrap().is_empty());
    assert!(tasks_update(task.id.clone(), input(json!({"progress":50}))).is_err());
    assert!(tasks_move(task.id.clone(), input(json!({"toDate":null}))).is_err());
    assert!(tasks_carry_over(Some("2026-11-03".into())).is_err());
    let persisted = tasks_search("rollback fixture".into(), None).unwrap();
    assert_eq!(persisted[0].progress, 0);
    assert_eq!(persisted[0].scheduled_date.as_deref(), Some("2026-11-01"));
    db::with_conn(|conn| conn.execute_batch(
        "DROP TRIGGER fail_move; CREATE TEMP TRIGGER fail_ref BEFORE INSERT ON task_log_references BEGIN SELECT RAISE(FAIL, 'injected reference failure'); END;"
    ).map_err(|e| e.to_string())).unwrap();
    assert!(tasks_add_log(input(json!({"taskId":task.id,"logDate":"2026-11-03","content":"must roll back", "references":[{"kind":"file","target":"fixture.md"}]}))).is_err());
    assert!(tasks_list_logs(task.id.clone()).unwrap().is_empty());
    db::with_conn(|conn| conn.execute_batch("DROP TRIGGER fail_ref;").map_err(|e| e.to_string())).unwrap();
    let child = tasks_create(input(json!({"title":"rollback child","parentId":task.id}))).unwrap();
    tasks_add_log(input(json!({"taskId":task.id,"logDate":"2026-11-03","content":"keep me"}))).unwrap();
    db::with_conn(|conn| conn.execute_batch(
        "CREATE TEMP TRIGGER fail_delete BEFORE DELETE ON tasks BEGIN SELECT RAISE(FAIL, 'injected delete failure'); END;"
    ).map_err(|e| e.to_string())).unwrap();
    assert!(tasks_delete(task.id.clone()).is_err());
    assert_eq!(tasks_list_logs(task.id.clone()).unwrap().len(), 1);
    assert_eq!(tasks_search("rollback child".into(), None).unwrap()[0].parent_id.as_deref(), Some(task.id.as_str()));
    db::with_conn(|conn| conn.execute_batch("DROP TRIGGER fail_delete;").map_err(|e| e.to_string())).unwrap();
    tasks_delete(task.id).unwrap();
    tasks_delete(child.id).unwrap();
}

#[test]
fn legacy_migration_rolls_back_partial_import_and_retries_without_duplicates() {
    let _guard = db_guard();
    let source = crate::commands::config::get_data_dir().join("mindmap.db");
    if let Some(parent) = source.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    let _ = std::fs::remove_file(&source);
    let conn = rusqlite::Connection::open(&source).unwrap();
    conn.execute_batch(
        "CREATE TABLE mindmap_documents(id TEXT, name TEXT, project_dir TEXT);
         CREATE TABLE mindmap_nodes(id TEXT, name TEXT, plan_at TEXT, document_id TEXT);
         INSERT INTO mindmap_documents VALUES('fixture', 'legacy fixture', '');
         INSERT INTO mindmap_nodes VALUES('one','legacy fixture first','2026-11-03T10:00:00','fixture');
         INSERT INTO mindmap_nodes VALUES('two','legacy fixture second','2026-11-03T10:00:00','fixture');"
    ).unwrap();
    drop(conn);
    db::with_conn(|conn| {
        conn.execute_batch("CREATE TEMP TRIGGER fail_import BEFORE INSERT ON tasks WHEN NEW.title='legacy fixture second' BEGIN SELECT RAISE(FAIL, 'injected import failure'); END;").map_err(|e| e.to_string())?;
        assert_eq!(super::migrate::migrate_mindmap_plans(conn)?, 0);
        assert!(db::get_meta(conn, "mindmap_plan_migration_v1")?.is_none());
        conn.execute_batch("DROP TRIGGER fail_import;").map_err(|e| e.to_string())
    }).unwrap();
    assert!(tasks_search("legacy fixture".into(), None).unwrap().is_empty());
    db::with_conn(|conn| {
        assert_eq!(super::migrate::migrate_mindmap_plans(conn)?, 2);
        assert_eq!(super::migrate::migrate_mindmap_plans(conn)?, 0);
        Ok(())
    }).unwrap();
    assert_eq!(tasks_search("legacy fixture".into(), None).unwrap().len(), 2);
    std::fs::remove_file(source).unwrap();
}

#[test]
fn explicit_status_and_progress_stay_in_sync() {
    let _guard = db_guard();
    let task = tasks_create(input(json!({
        "title": "five-state fixture", "scheduledDate": "2026-12-01"
    }))).unwrap();
    assert_eq!(task.status.as_str(), "not_started");
    assert_eq!(task.progress, 0);

    // 显式状态优先：进行中不能停在 0 / 100
    let task = tasks_update(task.id.clone(), input(json!({
        "status": "in_progress", "progress": 100
    }))).unwrap();
    assert_eq!(task.status.as_str(), "in_progress");
    assert_eq!(task.progress, 1);
    assert!(task.completed_at.is_none());

    // 显式改进度回到活动三态
    let task = tasks_set_progress(task.id.clone(), input(json!({"progress": 100}))).unwrap();
    assert_eq!(task.status.as_str(), "completed");
    assert_eq!(task.progress, 100);
    assert!(task.completed_at.is_some());

    // 已删除 / 已废弃为非活动状态：进度冻结，默认查询不可见，但全量列表可见
    let task = tasks_update(task.id.clone(), input(json!({"status": "deleted"}))).unwrap();
    assert_eq!(task.status.as_str(), "deleted");
    assert_eq!(task.progress, 100);
    assert!(tasks_search("five-state fixture".into(), None)
        .unwrap()
        .is_empty());
    assert!(tasks_list_all()
        .unwrap()
        .iter()
        .any(|item| item.id == task.id));

    let task = tasks_update(task.id.clone(), input(json!({"status": "abandoned"}))).unwrap();
    assert_eq!(task.status.as_str(), "abandoned");
    assert_eq!(task.progress, 100);

    let task = tasks_update(task.id.clone(), input(json!({"status": "not_started"}))).unwrap();
    assert_eq!(task.status.as_str(), "not_started");
    assert_eq!(task.progress, 0);
    assert!(task.completed_at.is_none());

    let task = tasks_update(task.id.clone(), input(json!({"status": "deleted"}))).unwrap();
    let task = tasks_set_progress(task.id.clone(), input(json!({"progress": 50}))).unwrap();
    assert_eq!(task.status.as_str(), "in_progress");
    assert_eq!(task.progress, 50);
    tasks_delete(task.id).unwrap();
}

#[test]
fn status_backfill_is_idempotent_on_reopen() {
    let _guard = db_guard();
    let done = tasks_create(input(json!({"title": "backfill done", "progress": 100}))).unwrap();
    let active = tasks_create(input(json!({"title": "backfill active", "progress": 40}))).unwrap();
    let archived = tasks_create(input(json!({"title": "backfill archived"}))).unwrap();

    // 模拟老库：状态列存在但尚未按 progress / archived 回填
    db::with_conn(|conn| {
        conn.execute(
            "UPDATE tasks SET status = 'not_started', archived = 0 WHERE id IN (?1, ?2, ?3)",
            rusqlite::params![done.id.clone(), active.id.clone(), archived.id.clone()],
        )
        .map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE tasks SET archived = 1 WHERE id = ?1",
            rusqlite::params![archived.id.clone()],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    })
    .unwrap();

    db::init_db().unwrap();
    let all = tasks_list_all().unwrap();
    let find = |id: &str| {
        all.iter()
            .find(|item| item.id == id)
            .unwrap()
            .status
            .as_str()
    };
    assert_eq!(find(&done.id), "completed");
    assert_eq!(find(&active.id), "in_progress");
    assert_eq!(find(&archived.id), "deleted");

    db::init_db().unwrap();
    let all = tasks_list_all().unwrap();
    assert_eq!(
        all.iter()
            .find(|item| item.id == done.id)
            .unwrap()
            .status
            .as_str(),
        "completed"
    );

    for id in [done.id, active.id, archived.id] {
        tasks_delete(id).unwrap();
    }
}

#[test]
fn folders_group_tasks_and_delete_returns_them_to_ungrouped() {
    let _guard = db_guard();
    assert!(tasks_create_folder(input(json!({"name":"  "}))).is_err());

    let folder = tasks_create_folder(input(json!({"name":"  Work  "}))).unwrap();
    assert_eq!(folder.name, "Work");
    let folder = tasks_update_folder(folder.id.clone(), input(json!({"name":"Projects"}))).unwrap();
    assert_eq!(folder.name, "Projects");

    let parent = tasks_create(input(json!({"title":"folder fixture parent"}))).unwrap();
    let child = tasks_create(input(json!({
        "title":"folder fixture child", "parentId":parent.id
    }))).unwrap();
    assert!(parent.folder_id.is_none());

    let moved = tasks_move_to_folder(
        parent.id.clone(),
        input(json!({"folderId":folder.id})),
    ).unwrap();
    assert_eq!(moved.folder_id.as_deref(), Some(folder.id.as_str()));
    let all = tasks_list_all().unwrap();
    assert_eq!(
        all.iter().find(|t| t.id == child.id).unwrap().folder_id.as_deref(),
        Some(folder.id.as_str()),
        "children should follow the dragged parent"
    );

    let moved_child = tasks_move_to_folder(child.id.clone(), input(json!({"folderId":null}))).unwrap();
    assert!(moved_child.folder_id.is_none());
    let all = tasks_list_all().unwrap();
    assert_eq!(
        all.iter().find(|t| t.id == parent.id).unwrap().folder_id.as_deref(),
        Some(folder.id.as_str())
    );
    assert!(tasks_move_to_folder(parent.id.clone(), input(json!({"folderId":"missing"}))).is_err());

    tasks_delete_folder(folder.id.clone()).unwrap();
    let all = tasks_list_all().unwrap();
    assert!(all.iter().find(|t| t.id == parent.id).unwrap().folder_id.is_none());
    assert!(tasks_list_folders().unwrap().iter().all(|f| f.id != folder.id));

    tasks_delete(parent.id).unwrap();
    tasks_delete(child.id).unwrap();
}
