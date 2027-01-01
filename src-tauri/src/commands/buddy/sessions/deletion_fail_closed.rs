//! 会话删除的 fail-closed 回归测试。
//!
//! 抽成独立文件的原因：`sessions/tests.rs` 在 `scripts/large-file-baseline.json` 的
//! 存量白名单里（只许收缩），新增回归用例不能继续堆在它里面（AUDIT-049）。

use super::*;

/// 缓存清不掉时必须保留 DB 行作为重试锚点，绝不报"删完了"。
#[test]
fn delete_workbuddy_sessions_at_keeps_row_when_cache_broken() {
    let root = temp_dir("del-bad-cache");
    let id = "conv-bad-cache";
    make_workbuddy_db(&root, id, "缓存坏了");
    let app = root.join("app");
    std::fs::create_dir_all(&app).unwrap();
    std::fs::write(app.join("sessions.json"), "not-json").unwrap();

    let mut report = BuddySessionDeleteReport::default();
    delete_workbuddy_sessions_at(&root, &[], &[id.to_string()], &mut report);

    assert_eq!(report.db_deleted, 0);
    assert!(!report.errors.is_empty());
    let rows: i64 = Connection::open(root.join("workbuddy.db"))
        .unwrap()
        .query_row("SELECT COUNT(*) FROM sessions", [], |r| r.get(0))
        .unwrap();
    assert_eq!(rows, 1);

    let _ = std::fs::remove_dir_all(&root);
}

/// 缓存不可解析时必须**一个正文都不删**（fail-closed）。
///
/// 回归 2026-12-05 审查发现的顺序缺陷：原实现先删正文再清缓存，缓存损坏时正文已丢、
/// DB 行却因缓存报错而保留 —— 用户永久丢正文，且重试永远失败。
/// 对齐 WorkDaddy `session-delete-confinement.test.js`：
/// "unreadable app cache fails before deleting session files"。
#[test]
fn delete_workbuddy_sessions_at_keeps_body_when_cache_broken() {
    let root = temp_dir("del-bad-cache-body");
    let id = "conv-body-safe";
    make_workbuddy_db(&root, id, "正文必须保住");
    // 铺真实正文：projects/<ws>/<id>.jsonl + <id>/
    let project = root.join("projects").join("ws");
    std::fs::create_dir_all(project.join(id)).unwrap();
    std::fs::write(project.join(format!("{}.jsonl", id)), "{}").unwrap();
    let app = root.join("app");
    std::fs::create_dir_all(&app).unwrap();
    std::fs::write(app.join("sessions.json"), "not-json").unwrap();

    let mut report = BuddySessionDeleteReport::default();
    delete_workbuddy_sessions_at(&root, &[], &[id.to_string()], &mut report);

    // 缓存坏了 → 正文、DB 行全部原样保留，用户修好缓存后可重试。
    assert!(
        project.join(format!("{}.jsonl", id)).is_file(),
        "缓存不可用时正文被删除了（数据丢失）"
    );
    assert!(project.join(id).is_dir(), "会话正文目录被删除了");
    assert_eq!(report.files_removed, 0);
    assert_eq!(report.db_deleted, 0);
    assert!(!report.errors.is_empty());
    let rows: i64 = Connection::open(root.join("workbuddy.db"))
        .unwrap()
        .query_row("SELECT COUNT(*) FROM sessions", [], |r| r.get(0))
        .unwrap();
    assert_eq!(rows, 1);

    let _ = std::fs::remove_dir_all(&root);
}

/// 缓存格式不符（条目里没有可识别的 id 字段）同样必须 fail-closed，不删正文。
#[test]
fn delete_workbuddy_sessions_at_keeps_body_when_cache_schema_unknown() {
    let root = temp_dir("del-unknown-cache");
    let id = "conv-unknown-cache";
    make_workbuddy_db(&root, id, "缓存格式不符");
    let project = root.join("projects").join("ws");
    std::fs::create_dir_all(project.join(id)).unwrap();
    std::fs::write(project.join(format!("{}.jsonl", id)), "{}").unwrap();
    let app = root.join("app");
    std::fs::create_dir_all(&app).unwrap();
    // 条目里没有 conversationId / sessionId / id 任一字段
    std::fs::write(app.join("sessions.json"), r#"[{"unexpectedKey":"x"}]"#).unwrap();

    let mut report = BuddySessionDeleteReport::default();
    delete_workbuddy_sessions_at(&root, &[], &[id.to_string()], &mut report);

    assert!(
        project.join(format!("{}.jsonl", id)).is_file(),
        "缓存格式不符时正文被删除了"
    );
    assert_eq!(report.files_removed, 0);
    assert_eq!(report.db_deleted, 0);
    assert!(!report.errors.is_empty());

    let _ = std::fs::remove_dir_all(&root);
}

/// 缓存正常时仍然要删正文 + 缓存条目 + DB 行（确认 fail-closed 没把正常路径也挡掉）。
#[test]
fn delete_workbuddy_sessions_at_still_deletes_when_cache_healthy() {
    let root = temp_dir("del-good-cache");
    let id = "conv-good-cache";
    make_workbuddy_db(&root, id, "正常删除");
    let project = root.join("projects").join("ws");
    std::fs::create_dir_all(project.join(id)).unwrap();
    std::fs::write(project.join(format!("{}.jsonl", id)), "{}").unwrap();
    let app = root.join("app");
    std::fs::create_dir_all(&app).unwrap();
    std::fs::write(
        app.join("sessions.json"),
        format!(r#"[{{"conversationId":"{}"}}]"#, id),
    )
    .unwrap();

    let mut report = BuddySessionDeleteReport::default();
    delete_workbuddy_sessions_at(&root, &[], &[id.to_string()], &mut report);

    assert!(report.errors.is_empty(), "errors: {:?}", report.errors);
    assert!(!project.join(format!("{}.jsonl", id)).exists());
    assert!(!project.join(id).exists());
    assert_eq!(report.db_deleted, 1);
    let cache = std::fs::read_to_string(app.join("sessions.json")).unwrap();
    assert!(
        !cache.contains(id),
        "缓存条目必须被清掉，否则客户端会复活会话"
    );

    let _ = std::fs::remove_dir_all(&root);
}
