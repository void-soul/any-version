use super::*;

fn columns_of(
    connection: &rusqlite::Connection,
    table: &str,
) -> std::collections::HashSet<String> {
    table_column_names(connection, table).expect("表必须存在")
}

fn setup(with_transport: bool, with_folders: bool) -> rusqlite::Connection {
    let connection = rusqlite::Connection::open_in_memory().unwrap();
    connection
        .execute_batch(
            "CREATE TABLE sessions (id TEXT PRIMARY KEY, user_id TEXT, cwd TEXT, space_id INTEGER, deleted_at INTEGER);
             CREATE TABLE spaces (id INTEGER PRIMARY KEY, user_id TEXT, status TEXT, deleted_at INTEGER, primary_folder_path TEXT, create_folder_path TEXT);
             INSERT INTO sessions (id, user_id, cwd, space_id, deleted_at) VALUES
               ('s1', 'old', 'E:/work/proj', 7, NULL),
               ('s2', 'old', 'E:/work/other', 7, NULL),
               ('s3', 'old', 'E:/work/proj', NULL, NULL);",
        )
        .unwrap();
    if with_transport {
        connection
            .execute_batch("ALTER TABLE spaces ADD COLUMN transport TEXT;")
            .unwrap();
    }
    if with_folders {
        connection
            .execute_batch("CREATE TABLE space_folders (space_id INTEGER, path TEXT);")
            .unwrap();
    }
    connection
}

/// 与生产同一条 UPDATE（含 space_id 子查询），只是把事务外的拼装抽出来复现。
fn rebind(connection: &rusqlite::Connection, id: &str, cwd: &str) {
    let subquery = space_rebind_subquery(connection, &columns_of(connection, "sessions"))
        .expect("当前表结构应支持 space 重绑");
    let sql = format!(
        "UPDATE sessions SET user_id = ?1, \
         space_id = CASE WHEN space_id IS NULL THEN NULL ELSE ({}) END \
         WHERE id = ?2 AND deleted_at IS NULL",
        subquery
    );
    let normalized = cwd
        .trim()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_string();
    connection
        .execute(&sql, rusqlite::params!["new", id, normalized])
        .unwrap();
}

fn space_id_of(connection: &rusqlite::Connection, id: &str) -> Option<i64> {
    connection
        .query_row("SELECT space_id FROM sessions WHERE id = ?1", [id], |row| {
            row.get(0)
        })
        .unwrap()
}

#[test]
fn unique_target_space_is_rebound() {
    let connection = setup(false, false);
    connection
        .execute_batch(
            "INSERT INTO spaces (id, user_id, status, deleted_at, primary_folder_path, create_folder_path)
             VALUES (11, 'new', 'active', NULL, 'E:/work/proj', NULL);",
        )
        .unwrap();
    // cwd 尾部斜杠由规范化去掉
    rebind(&connection, "s1", "E:/work/proj/");
    assert_eq!(space_id_of(&connection, "s1"), Some(11));
}

#[test]
fn ambiguous_or_missing_target_space_drops_the_reference() {
    let connection = setup(false, false);
    connection
        .execute_batch(
            "INSERT INTO spaces (id, user_id, status, deleted_at, primary_folder_path, create_folder_path)
             VALUES (11, 'new', 'active', NULL, 'E:/work/proj', NULL),
                    (12, 'new', 'active', NULL, 'E:/work/proj', NULL);",
        )
        .unwrap();
    rebind(&connection, "s1", "E:/work/proj");
    assert_eq!(
        space_id_of(&connection, "s1"),
        None,
        "多匹配必须置 NULL，不能保留源账号的 space id"
    );
    rebind(&connection, "s2", "E:/work/other");
    assert_eq!(space_id_of(&connection, "s2"), None, "无匹配同样置 NULL");
}

#[test]
fn source_account_space_and_null_rows_are_never_carried_over() {
    let connection = setup(false, false);
    // 只有源账号有对应 space：目标账号匹配不到 → NULL（不跨属主引用）
    connection
        .execute_batch(
            "INSERT INTO spaces (id, user_id, status, deleted_at, primary_folder_path, create_folder_path)
             VALUES (7, 'old', 'active', NULL, 'E:/work/proj', NULL);",
        )
        .unwrap();
    rebind(&connection, "s1", "E:/work/proj");
    assert_eq!(space_id_of(&connection, "s1"), None);
    // 本来就是 NULL 的行保持 NULL（不凭空绑 space）
    rebind(&connection, "s3", "E:/work/proj");
    assert_eq!(space_id_of(&connection, "s3"), None);
}

#[test]
fn space_folders_and_local_transport_are_honoured() {
    let connection = setup(true, true);
    connection
        .execute_batch(
            "INSERT INTO spaces (id, user_id, status, deleted_at, primary_folder_path, create_folder_path, transport)
             VALUES (21, 'new', 'active', NULL, NULL, NULL, 'local');
             INSERT INTO space_folders (space_id, path) VALUES (21, 'E:\\work\\proj');",
        )
        .unwrap();
    // 反斜杠路径由 SQL 侧规范化成与 cwd 一致
    rebind(&connection, "s1", "E:/work/proj");
    assert_eq!(space_id_of(&connection, "s1"), Some(21));
}

#[test]
fn unsupported_schema_falls_back_to_user_id_only() {
    let connection = rusqlite::Connection::open_in_memory().unwrap();
    connection
        .execute_batch("CREATE TABLE sessions (id TEXT PRIMARY KEY, user_id TEXT);")
        .unwrap();
    assert!(
        space_rebind_subquery(&connection, &columns_of(&connection, "sessions")).is_none(),
        "没有 space_id 列时必须退化为只改 user_id"
    );
}
