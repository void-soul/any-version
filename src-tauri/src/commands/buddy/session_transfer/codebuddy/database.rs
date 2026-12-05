use super::*;

/// `codebuddy-sessions.vscdb` 的 `session:%` 记录 userId 重映射。
/// WorkBuddy 旧版 vscdb 合并也复用本函数。
///
/// `reassign_all` = 共享目录模式：所有账号读写同一份 history，客户端仍按 `userId` 过滤列表，
/// 因此必须把**全部** `session:%` 记录收敛到 `target_uid`，否则切号后只剩「上次 remap 过的
/// 那批」可见，其余会话文件都在共享根里、列表却消失（2026-12-05 真机：396 条记录只归属
/// 3 个 uid，共享根 509 个会话目录里 148 个在 UI 上不可见）。
/// 非共享模式保持原语义：只改 `source_uid` 那批，其余账号的记录不动。
pub(in crate::commands::buddy::session_transfer) fn remap_session_vscdb_user_id(
    db_path: &Path,
    source_uid: &str,
    target_uid: &str,
    backup_root: &Path,
) -> Result<usize, String> {
    remap_session_vscdb_user_id_scoped(
        db_path,
        source_uid,
        target_uid,
        backup_root,
        false,
        &std::collections::HashMap::new(),
    )
}

/// 非共享模式 + 置顶携带：把源账号 catalog 里的置顶状态注入 vscdb 记录。
///
/// 客户端 importer 的 `toCatalogEntry` 优先读 vscdb `session:%` 元数据的 `pinned` / `pinnedAt`
/// （工作区 `index.json` 只是 fallback），所以注入这里就能把 pin 带到目标账号；
/// 共享模式不需要（catalog 行原地改 `user_id`，pin 天然保留）。
pub(in crate::commands::buddy::session_transfer) fn remap_session_vscdb_user_id_with_pins(
    db_path: &Path,
    source_uid: &str,
    target_uid: &str,
    backup_root: &Path,
    pins: &std::collections::HashMap<String, i64>,
) -> Result<usize, String> {
    remap_session_vscdb_user_id_scoped(db_path, source_uid, target_uid, backup_root, false, pins)
}

/// 共享目录模式专用：把**所有** `session:%` 记录的 userId 收敛到 `target_uid`。
pub(in crate::commands::buddy::session_transfer) fn reassign_all_session_vscdb_user_id(
    db_path: &Path,
    target_uid: &str,
    backup_root: &Path,
) -> Result<usize, String> {
    remap_session_vscdb_user_id_scoped(
        db_path,
        "",
        target_uid,
        backup_root,
        true,
        &std::collections::HashMap::new(),
    )
}

fn remap_session_vscdb_user_id_scoped(
    db_path: &Path,
    source_uid: &str,
    target_uid: &str,
    backup_root: &Path,
    reassign_all: bool,
    pins: &std::collections::HashMap<String, i64>,
) -> Result<usize, String> {
    if !db_path.is_file() {
        return Ok(0);
    }
    reject_symlink_if_exists(db_path)?;
    let mut connection = rusqlite::Connection::open(db_path).map_err(|e| {
        format!(
            "打开 CodeBuddy CN 会话数据库失败: path={}, error={}",
            db_path.display(),
            e
        )
    })?;
    connection
        .busy_timeout(std::time::Duration::from_secs(5))
        .map_err(|e| format!("设置 CodeBuddy CN 会话数据库超时失败: {}", e))?;

    let mut updates = Vec::new();
    let mut injected_pins: Vec<(String, i64)> = Vec::new();
    {
        let mut statement = connection
            .prepare("SELECT key, value FROM ItemTable WHERE key LIKE 'session:%'")
            .map_err(|e| format!("读取 CodeBuddy CN 会话数据库失败: {}", e))?;
        let rows = statement
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(|e| format!("查询 CodeBuddy CN 会话数据库失败: {}", e))?;
        for row in rows {
            let (key, raw_value) =
                row.map_err(|e| format!("读取 CodeBuddy CN 会话记录失败: {}", e))?;
            let Ok(mut value) = serde_json::from_str::<Value>(&raw_value) else {
                continue;
            };
            let Some(object) = value.as_object_mut() else {
                continue;
            };
            let current = object.get("userId").and_then(Value::as_str);
            // 共享模式：只要不是目标 uid 就收敛（含空/缺失 userId 的记录）。
            // 非共享模式：严格只改 source_uid，避免动到其它账号的记录。
            let should_update = if reassign_all {
                current != Some(target_uid)
            } else {
                current == Some(source_uid)
            };
            if !should_update {
                continue;
            }
            object.insert("userId".to_string(), Value::String(target_uid.to_string()));
            // 置顶携带：客户端 importer 优先读 vscdb 元数据的 pinned / pinnedAt。
            // 只给源账号已置顶的会话注入；不给未置顶的写 `pinned: false`（避免覆盖目标侧状态）。
            if !pins.is_empty() {
                if let Some(conversation_id) = key.strip_prefix("session:") {
                    if let Some(pinned_at) = pins.get(conversation_id) {
                        object.insert("pinned".to_string(), Value::Bool(true));
                        object.insert("pinnedAt".to_string(), Value::from(*pinned_at));
                        injected_pins.push((conversation_id.to_string(), *pinned_at));
                        eprintln!(
                            "[Buddy CN Transfer] 注入置顶: conversationId={}, pinnedAt={}",
                            conversation_id, pinned_at
                        );
                    }
                }
            }
            let serialized = serde_json::to_string(&value)
                .map_err(|e| format!("序列化 CodeBuddy CN 会话记录失败: {}", e))?;
            updates.push((key, serialized));
        }
    }
    if updates.is_empty() {
        eprintln!(
            "[Buddy CN Transfer] vscdb 无需改写（source_uid={}, target_uid={}, 共享模式={}）",
            source_uid, target_uid, reassign_all
        );
        return Ok(0);
    }
    eprintln!(
        "[Buddy CN Transfer] vscdb 待改写 {} 条记录，注入置顶 {} 条（源账号 catalog 置顶共 {} 条）",
        updates.len(),
        injected_pins.len(),
        pins.len()
    );

    std::fs::create_dir_all(backup_root).map_err(|e| {
        format!(
            "创建 CodeBuddy CN 会话数据库备份目录失败: path={}, error={}",
            backup_root.display(),
            e
        )
    })?;
    std::fs::copy(db_path, backup_root.join("codebuddy-sessions.vscdb")).map_err(|e| {
        format!(
            "备份 CodeBuddy CN 会话数据库失败: path={}, error={}",
            db_path.display(),
            e
        )
    })?;

    let transaction = connection
        .transaction()
        .map_err(|e| format!("开启 CodeBuddy CN 会话数据库事务失败: {}", e))?;
    for (key, value) in &updates {
        transaction
            .execute(
                "UPDATE ItemTable SET value = ?1 WHERE key = ?2",
                rusqlite::params![value, key],
            )
            .map_err(|e| format!("更新 CodeBuddy CN 会话 userId 失败: {}", e))?;
    }
    transaction
        .commit()
        .map_err(|e| format!("提交 CodeBuddy CN 会话数据库事务失败: {}", e))?;
    eprintln!(
        "[Buddy CN Transfer] vscdb 改写完成: target_uid={}, 记录 {} 条, 注入置顶 {} 条",
        target_uid,
        updates.len(),
        injected_pins.len()
    );
    Ok(updates.len())
}
