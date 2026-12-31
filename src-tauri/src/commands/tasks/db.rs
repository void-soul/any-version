use std::path::PathBuf;
use std::sync::Mutex;

use rusqlite::Connection;

use crate::commands::config::get_data_dir;

/// 全局数据库连接（Mutex 保护，WAL 模式）。
static DB_CONN: Mutex<Option<Connection>> = Mutex::new(None);

/// 新模型 schema 版本。低于该版本的旧库不做数据迁移，直接重建全部表。
pub const SCHEMA_VERSION: i64 = 2;

/// 任务数据库文件路径：~/.any-version/tasks.db
fn db_path() -> PathBuf {
    get_data_dir().join("tasks.db")
}

const DROP_LEGACY_SQL: &str = r#"
    DROP TABLE IF EXISTS task_log_references;
    DROP TABLE IF EXISTS task_logs;
    DROP TABLE IF EXISTS task_moves;
    DROP TABLE IF EXISTS task_stickers;
    DROP TABLE IF EXISTS task_folders;
    DROP TABLE IF EXISTS task_meta;
    DROP TABLE IF EXISTS task_operation_logs;
    DROP TABLE IF EXISTS task_attachments;
    DROP TABLE IF EXISTS task_contacts;
    DROP TABLE IF EXISTS task_notes;
    DROP TABLE IF EXISTS tasks;
"#;

const CREATE_SCHEMA_SQL: &str = r#"
    CREATE TABLE IF NOT EXISTS tasks (
        id             TEXT PRIMARY KEY,
        title          TEXT NOT NULL,
        status         TEXT NOT NULL DEFAULT 'not_started',
        parent_id      TEXT REFERENCES tasks(id) ON DELETE SET NULL,
        scheduled_date TEXT,
        sort_order     INTEGER NOT NULL DEFAULT 0,
        created_at     TEXT NOT NULL,
        updated_at     TEXT NOT NULL,
        completed_at   TEXT,
        color          TEXT
    );
    CREATE INDEX IF NOT EXISTS idx_tasks_parent ON tasks(parent_id);
    CREATE INDEX IF NOT EXISTS idx_tasks_status ON tasks(status);
    CREATE INDEX IF NOT EXISTS idx_tasks_date   ON tasks(scheduled_date);

    CREATE TABLE IF NOT EXISTS task_notes (
        id           TEXT PRIMARY KEY,
        task_id      TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
        content      TEXT NOT NULL,
        note_date    TEXT NOT NULL,
        created_at   TEXT NOT NULL,
        updated_at   TEXT NOT NULL,
        is_milestone INTEGER NOT NULL DEFAULT 0,
        is_key_point INTEGER NOT NULL DEFAULT 0
    );
    CREATE INDEX IF NOT EXISTS idx_task_notes_task ON task_notes(task_id);

    CREATE TABLE IF NOT EXISTS task_step_nodes (
        id         TEXT PRIMARY KEY,
        task_id    TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
        parent_id  TEXT REFERENCES task_step_nodes(id) ON DELETE CASCADE,
        text       TEXT NOT NULL,
        sort_order INTEGER NOT NULL DEFAULT 0,
        pos_x      REAL,
        pos_y      REAL,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL
    );
    CREATE INDEX IF NOT EXISTS idx_task_step_nodes_task ON task_step_nodes(task_id);
    CREATE INDEX IF NOT EXISTS idx_task_step_nodes_parent ON task_step_nodes(task_id, parent_id);

    CREATE TABLE IF NOT EXISTS task_contacts (
        id         TEXT PRIMARY KEY,
        task_id    TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
        role       TEXT NOT NULL,
        name       TEXT NOT NULL,
        remark     TEXT NOT NULL DEFAULT '',
        sort_order INTEGER NOT NULL DEFAULT 0,
        created_at TEXT NOT NULL
    );
    CREATE INDEX IF NOT EXISTS idx_task_contacts_task ON task_contacts(task_id);

    CREATE TABLE IF NOT EXISTS task_attachments (
        id         TEXT PRIMARY KEY,
        task_id    TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
        file_name  TEXT NOT NULL,
        file_path  TEXT NOT NULL,
        size_bytes INTEGER NOT NULL DEFAULT 0,
        created_at TEXT NOT NULL
    );
    CREATE INDEX IF NOT EXISTS idx_task_attachments_task ON task_attachments(task_id);

    CREATE TABLE IF NOT EXISTS task_operation_logs (
        id         TEXT PRIMARY KEY,
        task_id    TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
        action     TEXT NOT NULL,
        detail     TEXT NOT NULL DEFAULT '',
        created_at TEXT NOT NULL
    );
    CREATE INDEX IF NOT EXISTS idx_task_op_logs_task ON task_operation_logs(task_id);
"#;

/// 初始化或重建 schema（幂等）。user_version < SCHEMA_VERSION 时直接删旧表重建。
pub fn init_schema(conn: &Connection) -> Result<(), String> {
    conn.pragma_update(None, "foreign_keys", "ON")
        .map_err(|e| format!("开启外键失败: {e}"))?;
    let version: i64 = conn
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .unwrap_or(0);
    if version < SCHEMA_VERSION {
        conn.execute_batch(DROP_LEGACY_SQL)
            .map_err(|e| format!("清理旧任务表失败: {e}"))?;
        conn.pragma_update(None, "user_version", SCHEMA_VERSION)
            .map_err(|e| format!("更新 schema 版本失败: {e}"))?;
    }
    conn.execute_batch(CREATE_SCHEMA_SQL)
        .map_err(|e| format!("初始化任务表失败: {e}"))?;
    // v2 老库原地补列（CREATE TABLE IF NOT EXISTS 不会改已有表），不删数据、不触发重建。
    ensure_column(conn, "task_notes", "is_milestone", "INTEGER NOT NULL DEFAULT 0")?;
    ensure_column(conn, "task_notes", "is_key_point", "INTEGER NOT NULL DEFAULT 0")?;
    ensure_column(conn, "tasks", "color", "TEXT")
}

fn ensure_column(conn: &Connection, table: &str, column: &str, decl: &str) -> Result<(), String> {
    let names = {
        let mut stmt = conn
            .prepare(&format!("PRAGMA table_info({table})"))
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| r.get::<_, String>(1))
            .map_err(|e| e.to_string())?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|e| e.to_string())?
    };
    if names.iter().any(|name| name == column) {
        return Ok(());
    }
    conn.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {column} {decl}"))
        .map_err(|e| format!("升级字段 {table}.{column} 失败: {e}"))
}

fn build_connection() -> Result<Connection, String> {
    let path = db_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let conn = Connection::open(&path).map_err(|e| format!("打开任务数据库失败: {e}"))?;
    conn.pragma_update(None, "journal_mode", "WAL")
        .map_err(|e| format!("设置 WAL 模式失败: {e}"))?;
    init_schema(&conn)?;
    Ok(conn)
}

/// 初始化数据库（幂等）。
pub fn init_db() -> Result<(), String> {
    let conn = build_connection()?;
    *DB_CONN.lock().map_err(|e| format!("DB锁错误: {e}"))? = Some(conn);
    Ok(())
}

/// 以闭包方式借用连接，避免各处重复解锁样板代码。
pub fn with_conn<T, F>(f: F) -> Result<T, String>
where
    F: FnOnce(&mut Connection) -> Result<T, String>,
{
    let mut guard = DB_CONN.lock().map_err(|e| format!("DB锁错误: {e}"))?;
    if guard.is_none() {
        *guard = Some(build_connection()?);
    }
    let conn = guard.as_mut().ok_or("任务数据库未初始化")?;
    f(conn)
}

pub fn with_transaction<T>(f: impl FnOnce(&Connection) -> Result<T, String>) -> Result<T, String> {
    with_conn(|conn| {
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        let result = f(&tx)?;
        tx.commit().map_err(|e| e.to_string())?;
        Ok(result)
    })
}

/// 当前时间戳（UTC RFC3339，可被前端 `new Date(...)` 稳定解析）。
pub fn now_ts() -> String {
    chrono::Utc::now().to_rfc3339()
}

/// 今天日期 YYYY-MM-DD（本地时区，用于日记备注默认日期）。
pub fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

/// 生成唯一 id。
pub fn new_id(prefix: &str) -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    format!(
        "{}_{}_{}_{}",
        prefix,
        chrono::Local::now().format("%Y%m%d%H%M%S%3f"),
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )
}
