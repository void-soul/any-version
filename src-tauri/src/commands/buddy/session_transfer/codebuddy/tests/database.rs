use super::*;

#[test]
fn rejects_unsafe_uids() {
    for uid in ["", "../a", "a/b", "a\\b", "a..b", " a"] {
        assert!(validate_uid(uid).is_err(), "uid should be rejected: {uid}");
    }
    assert!(validate_uid("384c6dd0-c1bc-4ae2-a0d0-f70350c62f7b").is_ok());
}

/// 批量裁决落盘用的 action 名必须与 parse 成反函数（前端按它做 i18n）。
#[test]
fn conflict_action_roundtrips_through_as_str() {
    for action in [
        ConflictAction::Merge,
        ConflictAction::Overwrite,
        ConflictAction::Keep,
    ] {
        assert_eq!(ConflictAction::parse(action.as_str()).unwrap(), action);
    }
    assert!(ConflictAction::parse("nope").is_err());
}

#[test]
fn remaps_vscdb_user_id() {
    let dest = make_temp();
    let db_path = dest.join("codebuddy-sessions.vscdb");
    {
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.execute_batch(
                "CREATE TABLE ItemTable (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                INSERT INTO ItemTable VALUES ('session:1', '{\"userId\":\"source\",\"messages\":[]}');
                INSERT INTO ItemTable VALUES ('session:2', '{\"userId\":\"source\",\"messages\":[]}');
                INSERT INTO ItemTable VALUES ('session:3', '{\"userId\":\"target\",\"messages\":[]}');
                INSERT INTO ItemTable VALUES ('session:4', '{\"userId\":\"other\",\"messages\":[]}');",
            )
            .unwrap();
    }

    let backup_root = dest.join("backup");
    let changed = remap_session_vscdb_user_id(&db_path, "source", "target", &backup_root).unwrap();
    assert_eq!(changed, 2);

    let conn = rusqlite::Connection::open(&db_path).unwrap();
    let remaining: String = conn
        .query_row(
            "SELECT value FROM ItemTable WHERE key = 'session:1'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    let value: serde_json::Value = serde_json::from_str(&remaining).unwrap();
    assert_eq!(value["userId"].as_str(), Some("target"));
    assert!(backup_root.join("codebuddy-sessions.vscdb").is_file());
}

#[test]
fn missing_database_is_a_noop() {
    let dest = make_temp();
    assert_eq!(
        remap_session_vscdb_user_id(
            &dest.join("missing.vscdb"),
            "source",
            "target",
            &dest.join("backup")
        )
        .unwrap(),
        0
    );
}

/// 共享目录模式必须把**全部** session 记录收敛到目标 uid。
///
/// 回归 2026-12-05 真机故障：只 remap `source_uid` 时，其它账号创建的会话在 vscdb 里
/// 仍归属旧 uid，客户端按 `userId` 过滤列表就把它们全部隐藏（文件在、列表消失）。
#[test]
fn shared_mode_reassigns_every_session_row() {
    let dest = make_temp();
    let db_path = dest.join("codebuddy-sessions.vscdb");
    {
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.execute_batch(
                "CREATE TABLE ItemTable (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                INSERT INTO ItemTable VALUES ('session:1', '{\"userId\":\"source\",\"messages\":[]}');
                INSERT INTO ItemTable VALUES ('session:2', '{\"userId\":\"other-a\",\"messages\":[]}');
                INSERT INTO ItemTable VALUES ('session:3', '{\"userId\":\"other-b\",\"messages\":[]}');
                INSERT INTO ItemTable VALUES ('session:4', '{\"userId\":\"target\",\"messages\":[]}');
                INSERT INTO ItemTable VALUES ('session:5', '{\"messages\":[]}');
                INSERT INTO ItemTable VALUES ('notasession', '{\"userId\":\"other-a\"}');",
            )
            .unwrap();
    }

    let backup_root = dest.join("backup");
    let changed = reassign_all_session_vscdb_user_id(&db_path, "target", &backup_root).unwrap();
    // 4 条需要改：source / other-a / other-b / 无 userId；已是 target 的不动。
    assert_eq!(changed, 4);

    let conn = rusqlite::Connection::open(&db_path).unwrap();
    for key in ["session:1", "session:2", "session:3", "session:4", "session:5"] {
        let raw: String = conn
            .query_row(
                "SELECT value FROM ItemTable WHERE key = ?1",
                rusqlite::params![key],
                |row| row.get(0),
            )
            .unwrap();
        let value: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(
            value["userId"].as_str(),
            Some("target"),
            "{key} 应归属 target"
        );
    }
    // 非 session: 前缀的记录不能被碰。
    let other: String = conn
        .query_row(
            "SELECT value FROM ItemTable WHERE key = 'notasession'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    let value: serde_json::Value = serde_json::from_str(&other).unwrap();
    assert_eq!(value["userId"].as_str(), Some("other-a"));
    assert!(backup_root.join("codebuddy-sessions.vscdb").is_file());
}

/// 已是目标 uid 时不写库、不产生备份（重复切号幂等）。
#[test]
fn shared_mode_reassign_is_idempotent() {
    let dest = make_temp();
    let db_path = dest.join("codebuddy-sessions.vscdb");
    {
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.execute_batch(
                "CREATE TABLE ItemTable (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                INSERT INTO ItemTable VALUES ('session:1', '{\"userId\":\"target\"}');",
            )
            .unwrap();
    }
    let backup_root = dest.join("backup");
    assert_eq!(
        reassign_all_session_vscdb_user_id(&db_path, "target", &backup_root).unwrap(),
        0
    );
    assert!(!backup_root.join("codebuddy-sessions.vscdb").exists());
}

/// 非共享模式必须保持原语义：只改 source_uid，别的账号记录不动。
#[test]
fn non_shared_mode_still_only_touches_source_uid() {
    let dest = make_temp();
    let db_path = dest.join("codebuddy-sessions.vscdb");
    {
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.execute_batch(
                "CREATE TABLE ItemTable (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                INSERT INTO ItemTable VALUES ('session:1', '{\"userId\":\"source\"}');
                INSERT INTO ItemTable VALUES ('session:2', '{\"userId\":\"other\"}');",
            )
            .unwrap();
    }
    let backup_root = dest.join("backup");
    let changed =
        remap_session_vscdb_user_id(&db_path, "source", "target", &backup_root).unwrap();
    assert_eq!(changed, 1);

    let conn = rusqlite::Connection::open(&db_path).unwrap();
    let other: String = conn
        .query_row(
            "SELECT value FROM ItemTable WHERE key = 'session:2'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    let value: serde_json::Value = serde_json::from_str(&other).unwrap();
    assert_eq!(value["userId"].as_str(), Some("other"));
}

/// 非共享模式：源账号 catalog 的置顶状态要注入 vscdb 记录。
///
/// 客户端 importer 的 `toCatalogEntry` 优先读 vscdb `session:%` 元数据的 `pinned` / `pinnedAt`，
/// 所以注入这里 pin 才能跨账号带过去（共享模式靠 catalog 原地改 `user_id` 天然保留）。
#[test]
fn pins_are_injected_into_vscdb_records() {
    let dest = make_temp();
    let db_path = dest.join("codebuddy-sessions.vscdb");
    {
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE ItemTable (key TEXT PRIMARY KEY, value TEXT NOT NULL);
            INSERT INTO ItemTable VALUES ('session:1', '{\"userId\":\"source\",\"messages\":[]}');
            INSERT INTO ItemTable VALUES ('session:2', '{\"userId\":\"source\",\"messages\":[]}');
            INSERT INTO ItemTable VALUES ('session:3', '{\"userId\":\"other\",\"messages\":[]}');",
        )
        .unwrap();
    }
    let mut pins = std::collections::HashMap::new();
    pins.insert("1".to_string(), 1_700_000_000_000i64);

    let backup_root = dest.join("backup");
    let changed = remap_session_vscdb_user_id_with_pins(
        &db_path,
        "source",
        "target",
        &backup_root,
        &pins,
    )
    .unwrap();
    assert_eq!(changed, 2);

    let conn = rusqlite::Connection::open(&db_path).unwrap();
    let read = |key: &str| -> serde_json::Value {
        let raw: String = conn
            .query_row("SELECT value FROM ItemTable WHERE key = ?1", [key], |row| {
                row.get(0)
            })
            .unwrap();
        serde_json::from_str(&raw).unwrap()
    };

    let pinned = read("session:1");
    assert_eq!(pinned["userId"].as_str(), Some("target"));
    assert_eq!(pinned["pinned"], serde_json::json!(true));
    assert_eq!(pinned["pinnedAt"], serde_json::json!(1_700_000_000_000i64));

    // 未置顶的会话不写 pinned 字段（不覆盖目标侧已有状态）
    let plain = read("session:2");
    assert!(plain.get("pinned").is_none(), "{plain}");
    assert!(plain.get("pinnedAt").is_none(), "{plain}");

    // 其它账号的记录不动
    let untouched = read("session:3");
    assert_eq!(untouched["userId"].as_str(), Some("other"));
    assert!(untouched.get("pinned").is_none(), "{untouched}");
}
