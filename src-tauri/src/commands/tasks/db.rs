use std::sync::Mutex;

use crate::commands::config::get_data_dir;

/// 全局数据库连接（Mutex 保护，WAL 模式）。
/// 与 ai_usage.db 保持一致的连接管理风格。
static DB_CONN: Mutex<Option<rusqlite::Connection>> = Mutex::new(None);

/// 任务数据库文件路径：~/.any-version/tasks.db
fn db_path() -> std::path::PathBuf {
    get_data_dir().join("tasks.db")
}

/// 打开并初始化连接（不持有全局锁；由调用方在锁内调用，避免并发重复初始化）。
fn build_connection() -> Result<rusqlite::Connection, String> {
    let path = db_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let conn = rusqlite::Connection::open(&path).map_err(|e| format!("打开任务数据库失败: {}", e))?;

    conn.pragma_update(None, "journal_mode", "WAL")
        .map_err(|e| format!("设置 WAL 模式失败: {}", e))?;
    conn.pragma_update(None, "foreign_keys", "ON").ok();

    conn.execute_batch(
        r#"
        CREATE TABLE IF NOT EXISTS tasks (
            id               TEXT    PRIMARY KEY,
            title            TEXT    NOT NULL,
            description      TEXT    NOT NULL DEFAULT '',
            scheduled_date   TEXT,
            priority         TEXT    NOT NULL DEFAULT 'medium',
            status           TEXT    NOT NULL DEFAULT 'not_started',
            progress         INTEGER NOT NULL DEFAULT 0,
            sort_order       INTEGER NOT NULL DEFAULT 0,
            estimate_minutes INTEGER NOT NULL DEFAULT 0,
            tags             TEXT    NOT NULL DEFAULT '',
            archived         INTEGER NOT NULL DEFAULT 0,
            created_at       TEXT    NOT NULL,
            updated_at       TEXT    NOT NULL,
            completed_at     TEXT
        );
        CREATE INDEX IF NOT EXISTS idx_tasks_date     ON tasks(scheduled_date);
        CREATE INDEX IF NOT EXISTS idx_tasks_archived ON tasks(archived);
        CREATE INDEX IF NOT EXISTS idx_tasks_progress ON tasks(progress);

        CREATE TABLE IF NOT EXISTS task_folders (
            id            TEXT    PRIMARY KEY,
            name          TEXT    NOT NULL,
            sort_order    INTEGER NOT NULL DEFAULT 0,
            created_at    TEXT    NOT NULL,
            updated_at    TEXT    NOT NULL
        );

        CREATE TABLE IF NOT EXISTS task_logs (
            id              TEXT    PRIMARY KEY,
            task_id         TEXT    NOT NULL,
            log_date        TEXT    NOT NULL,
            content         TEXT    NOT NULL DEFAULT '',
            progress_before INTEGER NOT NULL DEFAULT 0,
            progress_after  INTEGER NOT NULL DEFAULT 0,
            minutes_spent   INTEGER NOT NULL DEFAULT 0,
            created_at      TEXT    NOT NULL,
            FOREIGN KEY(task_id) REFERENCES tasks(id) ON DELETE CASCADE
        );
        CREATE INDEX IF NOT EXISTS idx_logs_task ON task_logs(task_id);
        CREATE INDEX IF NOT EXISTS idx_logs_date ON task_logs(log_date);

        CREATE TABLE IF NOT EXISTS task_log_references (
            id TEXT PRIMARY KEY,
            log_id TEXT NOT NULL,
            kind TEXT NOT NULL,
            target TEXT NOT NULL,
            label TEXT NOT NULL DEFAULT '',
            FOREIGN KEY(log_id) REFERENCES task_logs(id) ON DELETE CASCADE
        );
        CREATE INDEX IF NOT EXISTS idx_log_refs_log ON task_log_references(log_id);

        CREATE TABLE IF NOT EXISTS task_moves (
            id            TEXT    PRIMARY KEY,
            task_id       TEXT    NOT NULL,
            from_status   TEXT    NOT NULL DEFAULT '',
            from_progress INTEGER NOT NULL DEFAULT 0,
            from_date     TEXT,
            to_status     TEXT    NOT NULL DEFAULT '',
            to_progress   INTEGER NOT NULL DEFAULT 0,
            to_date       TEXT,
            reason        TEXT    NOT NULL DEFAULT '',
            moved_at      TEXT    NOT NULL,
            FOREIGN KEY(task_id) REFERENCES tasks(id) ON DELETE CASCADE
        );
        CREATE INDEX IF NOT EXISTS idx_moves_task ON task_moves(task_id);
        CREATE INDEX IF NOT EXISTS idx_moves_at   ON task_moves(moved_at);
        "#,
    )
    .map_err(|e| format!("初始化任务表失败: {}", e))?;

    // 旧版本数据库没有 parent_id，使用幂等迁移补列。
    let has_parent_id: bool = conn
        .prepare("PRAGMA table_info(tasks)")
        .and_then(|mut stmt| {
            stmt.query_map([], |row| row.get::<_, String>(1))?.collect::<rusqlite::Result<Vec<_>>>()
        })
        .map(|columns| columns.iter().any(|column| column == "parent_id"))
        .unwrap_or(false);
    if !has_parent_id {
        conn.execute("ALTER TABLE tasks ADD COLUMN parent_id TEXT", [])
            .map_err(|e| format!("迁移任务父子关系字段失败: {}", e))?;
    }
    let task_columns: Vec<String> = conn
        .prepare("PRAGMA table_info(tasks)")
        .and_then(|mut stmt| stmt.query_map([], |row| row.get::<_, String>(1))?.collect::<rusqlite::Result<Vec<_>>>())
        .unwrap_or_default();
    // 文件夹归属：老库的全部任务保持未分组，不需要回填。
    if !task_columns.iter().any(|column| column == "folder_id") {
        conn.execute("ALTER TABLE tasks ADD COLUMN folder_id TEXT", [])
            .map_err(|e| format!("迁移任务文件夹字段失败: {}", e))?;
    }
    if !task_columns.iter().any(|column| column == "color") {
        conn.execute("ALTER TABLE tasks ADD COLUMN color TEXT NOT NULL DEFAULT '#f59e0b'", [])
            .map_err(|e| format!("迁移任务颜色字段失败: {}", e))?;
    }
    if !task_columns.iter().any(|column| column == "position_x") {
        conn.execute("ALTER TABLE tasks ADD COLUMN position_x REAL NOT NULL DEFAULT 0", [])
            .map_err(|e| format!("迁移任务横坐标字段失败: {}", e))?;
    }
    if !task_columns.iter().any(|column| column == "position_y") {
        conn.execute("ALTER TABLE tasks ADD COLUMN position_y REAL NOT NULL DEFAULT 0", [])
            .map_err(|e| format!("迁移任务纵坐标字段失败: {}", e))?;
    }
    if !task_columns.iter().any(|column| column == "detail") {
        conn.execute("ALTER TABLE tasks ADD COLUMN detail TEXT NOT NULL DEFAULT ''", [])
            .map_err(|e| format!("迁移任务详细内容字段失败: {}", e))?;
    }
    // 显式五态：老库按 progress + archived 幂等回填，避免旧任务状态丢失。
    if !task_columns.iter().any(|column| column == "status") {
        conn.execute(
            "ALTER TABLE tasks ADD COLUMN status TEXT NOT NULL DEFAULT 'not_started'",
            [],
        )
        .map_err(|e| format!("迁移任务状态字段失败: {}", e))?;
    }
    conn.execute_batch(
        "UPDATE tasks SET status = 'deleted' WHERE archived = 1;
         UPDATE tasks SET status = 'completed' WHERE status = 'not_started' AND progress >= 100;
         UPDATE tasks SET status = 'in_progress' WHERE status = 'not_started' AND progress > 0 AND progress < 100;
         CREATE INDEX IF NOT EXISTS idx_tasks_status ON tasks(status);",
    )
    .map_err(|e| format!("回填任务状态失败: {}", e))?;
    conn.execute("CREATE INDEX IF NOT EXISTS idx_tasks_parent ON tasks(parent_id)", [])
        .map_err(|e| format!("创建父任务索引失败: {}", e))?;
    conn.execute("CREATE INDEX IF NOT EXISTS idx_tasks_folder ON tasks(folder_id)", [])
        .map_err(|e| format!("创建文件夹索引失败: {}", e))?;

    // 贴纸表（白板便签，按系列隔离）
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS task_stickers (\
            id            TEXT    PRIMARY KEY,\
            series_id     TEXT    NOT NULL,\
            content       TEXT    NOT NULL DEFAULT '',\
            color         TEXT    NOT NULL DEFAULT '#fef3c7',\
            position_x    REAL    NOT NULL DEFAULT 0,\
            position_y    REAL    NOT NULL DEFAULT 0,\
            created_at    TEXT    NOT NULL,\
            updated_at    TEXT    NOT NULL\
        );\
        CREATE INDEX IF NOT EXISTS idx_stickers_series ON task_stickers(series_id);"
    )    .map_err(|e| format!("初始化贴纸表失败: {}", e))?;

    let sticker_columns: Vec<String> = conn.prepare("PRAGMA table_info(task_stickers)")
        .and_then(|mut stmt| stmt.query_map([], |row| row.get::<_, String>(1))?.collect::<rusqlite::Result<Vec<_>>>())
        .unwrap_or_default();
    if !sticker_columns.iter().any(|c| c == "series_id") {
        conn.execute("ALTER TABLE task_stickers ADD COLUMN series_id TEXT NOT NULL DEFAULT ''", [])
            .map_err(|e| format!("迁移贴纸系列字段失败: {}", e))?;
    }

    // 元数据表（key-value）：用于记录「一次性迁移是否已执行」等跨启动状态（见 migrate.rs）
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS task_meta (\
            key   TEXT PRIMARY KEY,\
            value TEXT NOT NULL DEFAULT ''\
        );",
    )
    .map_err(|e| format!("初始化元数据表失败: {}", e))?;

    Ok(conn)
}

/// 读一条元数据（不存在返回 None）。
pub fn get_meta(conn: &rusqlite::Connection, key: &str) -> Result<Option<String>, String> {
    match conn.query_row("SELECT value FROM task_meta WHERE key = ?1", [key], |row| {
        row.get::<_, String>(0)
    }) {
        Ok(value) => Ok(Some(value)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(format!("读取元数据失败: {}", e)),
    }
}

/// 写一条元数据（已存在则覆盖）。
pub fn set_meta(conn: &rusqlite::Connection, key: &str, value: &str) -> Result<(), String> {
    conn.execute(
        "INSERT INTO task_meta (key, value) VALUES (?1, ?2) \
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        rusqlite::params![key, value],
    )
    .map_err(|e| format!("写入元数据失败: {}", e))?;
    Ok(())
}

/// 初始化数据库（幂等）。
pub fn init_db() -> Result<(), String> {
    let conn = build_connection()?;
    *DB_CONN.lock().map_err(|e| format!("DB锁错误: {}", e))? = Some(conn);
    Ok(())
}

/// 以闭包方式借用连接，避免各处重复解锁样板代码。
pub fn with_conn<T, F>(f: F) -> Result<T, String>
where
    F: FnOnce(&mut rusqlite::Connection) -> Result<T, String>,
{
    // 检查 + 初始化 + 使用放在同一锁临界区，避免并发重复初始化覆盖连接。
    let mut guard = DB_CONN.lock().map_err(|e| format!("DB锁错误: {}", e))?;
    if guard.is_none() {
        *guard = Some(build_connection()?);
    }
    let conn = guard.as_mut().ok_or("任务数据库未初始化")?;
    f(conn)
}

/// Keep a command's task, log, reference and move records in one commit.
pub fn with_transaction<T>(f: impl FnOnce(&rusqlite::Connection) -> Result<T, String>) -> Result<T, String> {
    with_conn(|conn| {
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        let result = f(&tx)?;
        tx.commit().map_err(|e| e.to_string())?;
        Ok(result)
    })
}

/// 当前时间戳（UTC，RFC3339 带时区）。
/// 带时区偏移的 ISO 时间可被 `new Date(...)` 稳定解析，避免 naive datetime 在跨时区/换时区后语义漂移。
pub fn now_ts() -> String {
    chrono::Utc::now().to_rfc3339()
}

/// 今天日期 YYYY-MM-DD。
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
