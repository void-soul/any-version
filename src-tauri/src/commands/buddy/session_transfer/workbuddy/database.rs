use super::*;

/// WorkBuddy 5.x 主存储重映射：**只重映射有变化的会话**。
///
/// 语义参考 WorkDaddy `daemon.js` 的 auto-copy job（`references/workdaddy.md` §17）：
/// - 会话指纹 = DB `updated_at` + 会话正文本地落盘指纹（`projects/<hash>/<id>.jsonl` 等）；
/// - 与上次同步基线一致 → **跳过**（不写库、进 `skipped`）；
/// - 有变化 → 单独 `UPDATE` 该行（不再整库 UPDATE），进 `copied`；
/// - DB 有记录但磁盘正文缺失 → 仍然重映射，但记为 `partial` / `contentMissing` 提醒用户。
///
/// 无基线（首次同步或基线丢失）时全部按"有变化"处理，行为退化为原全量重映射。
pub(super) fn remap_workbuddy_database_user_id(
    db_path: &Path,
    target_uid: &str,
    backup_root: &Path,
    data_root: &Path,
    tracker: &mut SyncTracker,
) -> Result<usize, String> {
    if !db_path.is_file() {
        return Ok(0);
    }
    reject_symlink_if_exists(db_path)?;
    let mut connection = rusqlite::Connection::open(db_path).map_err(|e| {
        format!(
            "打开 WorkBuddy 会话数据库失败: path={}, error={}",
            db_path.display(),
            e
        )
    })?;
    connection
        .busy_timeout(Duration::from_secs(5))
        .map_err(|e| format!("设置 WorkBuddy 会话数据库超时失败: {}", e))?;

    let has_sessions_table: bool = connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='sessions')",
            [],
            |row| row.get(0),
        )
        .map_err(|e| format!("检查 WorkBuddy 会话数据库结构失败: {}", e))?;
    if !has_sessions_table {
        return Ok(0);
    }

    struct Candidate {
        id: String,
        label: String,
        /// 会话所属目录（`sessions.cwd`）；旧版表没有该列时为 None
        workspace: Option<String>,
        fingerprint: String,
        content_missing: bool,
        /// 重绑前的 `sessions.space_id`（旧版表没有该列时恒为 None）
        space_id: Option<String>,
    }

    // 不同 WorkBuddy 版本的 sessions 表列不完全一致（旧版可能没有 title / custom_title /
    // updated_at）。动态探测可用列后再拼 SQL，避免我们引入新的硬依赖。
    let columns: std::collections::HashSet<String> = {
        let mut statement = connection
            .prepare("PRAGMA table_info(sessions)")
            .map_err(|e| format!("读取 WorkBuddy 会话表结构失败: {}", e))?;
        let rows = statement
            .query_map([], |row| row.get::<_, String>(1))
            .map_err(|e| format!("读取 WorkBuddy 会话表结构失败: {}", e))?;
        let mut names = std::collections::HashSet::new();
        for row in rows {
            if let Ok(name) = row {
                names.insert(name.to_ascii_lowercase());
            }
        }
        names
    };
    let label_parts: Vec<&str> = ["custom_title", "title", "cwd"]
        .into_iter()
        .filter(|column| columns.contains(*column))
        .map(|column| match column {
            "cwd" => "cwd",
            other => match other {
                "custom_title" => "NULLIF(TRIM(custom_title), '')",
                _ => "NULLIF(TRIM(title), '')",
            },
        })
        .collect();
    let label_expression = if label_parts.is_empty() {
        "id".to_string()
    } else {
        format!("COALESCE({}, id)", label_parts.join(", "))
    };
    let updated_expression = if columns.contains("updated_at") {
        "updated_at"
    } else {
        "0"
    };
    // `cwd` 就是「会话所属目录」，旧版只把它拼进 label 的 COALESCE 里当兜底，
    // 明细上完全看不到；这里单独取出来作为独立的 workspace 字段。
    let workspace_expression = if columns.contains("cwd") {
        "cwd"
    } else {
        "NULL"
    };
    // 读出重绑前的 space 归属：只对原本非空的行打印重绑结果，避免刷屏
    let space_expression = if columns.contains("space_id") {
        "space_id"
    } else {
        "NULL"
    };

    let candidates: Vec<Candidate> = {
        let sql = format!(
            "SELECT id, {}, {}, {}, {} FROM sessions WHERE user_id != ?1 AND deleted_at IS NULL",
            label_expression, updated_expression, workspace_expression, space_expression
        );
        let mut statement = connection
            .prepare(&sql)
            .map_err(|e| format!("读取 WorkBuddy 会话索引失败: {}", e))?;
        let rows = statement
            .query_map([target_uid], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, Option<String>>(3)?,
                    row.get::<_, Option<rusqlite::types::Value>>(4)?,
                ))
            })
            .map_err(|e| format!("读取 WorkBuddy 会话索引失败: {}", e))?;
        let mut collected = Vec::new();
        for row in rows {
            let (id, label, updated_at, workspace, space_id) =
                row.map_err(|e| format!("读取 WorkBuddy 会话记录失败: {}", e))?;
            let content = session_sync::workbuddy_session_fingerprint(data_root, &id);
            collected.push(Candidate {
                fingerprint: session_sync::combined_fingerprint(updated_at, content.as_deref()),
                content_missing: content.is_none(),
                label: label.unwrap_or_else(|| id.clone()),
                // 空串 / 全空白与「表里没这一列」等价，统一收敛成 None
                workspace: workspace.filter(|w| !w.trim().is_empty()),
                space_id: space_id_text(space_id),
                id,
            });
        }
        collected
    };
    if candidates.is_empty() {
        return Ok(0);
    }

    let mut pending: Vec<&Candidate> = Vec::new();
    for candidate in &candidates {
        if tracker.is_unchanged(&candidate.id, &candidate.fingerprint) {
            tracker.record_in(
                &candidate.id,
                &candidate.label,
                SessionSyncStatus::Skipped,
                "unchanged",
                Some(candidate.fingerprint.clone()),
                candidate.workspace.clone(),
            );
        } else {
            pending.push(candidate);
        }
    }
    if pending.is_empty() {
        return Ok(0);
    }

    std::fs::create_dir_all(backup_root).map_err(|e| {
        format!(
            "创建 WorkBuddy 会话数据库备份目录失败: path={}, error={}",
            backup_root.display(),
            e
        )
    })?;
    backup_sqlite_database(db_path, backup_root)?;

    // space 归属重绑（对齐 WorkDaddy `copiedSessionSpaceValue`）：只改 `user_id` 会让
    // `sessions.space_id` 继续指向**源账号**的 space —— 切号后就是跨属主悬空引用。
    let space_rebind = space_rebind_subquery(&connection, &columns);
    match &space_rebind {
        Some(_) => eprintln!(
            "[Buddy WB Transfer] space 重绑已启用：sessions.space_id 按 cwd 绑定目标账号唯一 active space（唯一匹配才绑，0/多匹配置 NULL）"
        ),
        None => eprintln!(
            "[Buddy WB Transfer] space 重绑不可用（库结构缺 sessions.space_id / spaces 必需列），退化为只改 user_id"
        ),
    }
    let update_sql = match &space_rebind {
        Some(subquery) => format!(
            "UPDATE sessions SET user_id = ?1, \
             space_id = CASE WHEN space_id IS NULL THEN NULL ELSE ({}) END \
             WHERE id = ?2 AND deleted_at IS NULL",
            subquery
        ),
        None => "UPDATE sessions SET user_id = ?1 WHERE id = ?2 AND deleted_at IS NULL".to_string(),
    };

    let transaction = connection
        .transaction()
        .map_err(|e| format!("开启 WorkBuddy 会话数据库事务失败: {}", e))?;
    let mut changed = 0usize;
    let mut space_rebound = 0usize;
    let mut space_cleared = 0usize;
    let mut space_kept = 0usize;
    for candidate in pending {
        // 路径规范化口径与 SQL 里的 rtrim/replace 一致：去首尾空白、反斜杠转正斜杠、去尾部斜杠
        let normalized_cwd = candidate
            .workspace
            .as_deref()
            .map(|cwd| {
                cwd.trim()
                    .replace('\\', "/")
                    .trim_end_matches('/')
                    .to_string()
            })
            .unwrap_or_default();
        let updated = if space_rebind.is_some() {
            transaction.execute(
                &update_sql,
                rusqlite::params![target_uid, candidate.id, normalized_cwd],
            )
        } else {
            transaction.execute(&update_sql, rusqlite::params![target_uid, candidate.id])
        };
        match updated {
            Ok(rows) => {
                changed += rows;
                // 逐行核对：只对原本 space_id 非空的会话读回新值并打印
                if let Some(previous) = candidate.space_id.as_deref() {
                    let current = space_id_text(
                        transaction
                            .query_row(
                                "SELECT space_id FROM sessions WHERE id = ?1",
                                rusqlite::params![candidate.id],
                                |row| row.get::<_, Option<rusqlite::types::Value>>(0),
                            )
                            .ok()
                            .flatten(),
                    );
                    match current.as_deref() {
                        Some(now) if now == previous => {
                            space_kept += 1;
                            eprintln!(
                                "[Buddy WB Transfer] space 未变: id={}, space_id={}, cwd={}",
                                candidate.id,
                                now,
                                if normalized_cwd.is_empty() {
                                    "(空)"
                                } else {
                                    normalized_cwd.as_str()
                                }
                            );
                        }
                        Some(now) => {
                            space_rebound += 1;
                            eprintln!(
                                "[Buddy WB Transfer] space 重绑: id={}, {} -> {}, cwd={}",
                                candidate.id, previous, now, normalized_cwd
                            );
                        }
                        None => {
                            space_cleared += 1;
                            eprintln!(
                                "[Buddy WB Transfer] space 置空（目标账号无唯一匹配 active space）: id={}, 原 space_id={}, cwd={}",
                                candidate.id,
                                previous,
                                if normalized_cwd.is_empty() {
                                    "(空)"
                                } else {
                                    normalized_cwd.as_str()
                                }
                            );
                        }
                    }
                }
                let reason = if candidate.content_missing {
                    "contentMissing"
                } else if tracker.baseline_of(&candidate.id).is_none() {
                    "firstSync"
                } else {
                    "updated"
                };
                let status = if candidate.content_missing {
                    SessionSyncStatus::Partial
                } else {
                    SessionSyncStatus::Copied
                };
                tracker.record_in(
                    &candidate.id,
                    &candidate.label,
                    status,
                    reason,
                    Some(candidate.fingerprint.clone()),
                    candidate.workspace.clone(),
                );
            }
            Err(error) => {
                eprintln!(
                    "[Buddy WB Transfer] 会话 user_id 重映射失败: id={}, error={}",
                    candidate.id, error
                );
                tracker.record_in(
                    &candidate.id,
                    &candidate.label,
                    SessionSyncStatus::Failed,
                    "updateFailed",
                    None,
                    candidate.workspace.clone(),
                );
            }
        }
    }
    transaction
        .commit()
        .map_err(|e| format!("提交 WorkBuddy 会话数据库事务失败: {}", e))?;
    eprintln!(
        "[Buddy WB Transfer] user_id 重映射完成: target_uid={}, 改行数={}, space 重绑={}, 置空={}, 未变={}",
        target_uid, changed, space_rebound, space_cleared, space_kept
    );
    Ok(changed)
}

/// 备份 sqlite 主库 + -wal + -shm（WAL 模式下未 checkpoint 的数据在 -wal 里）。
pub(super) fn backup_sqlite_database(db_path: &Path, backup_root: &Path) -> Result<(), String> {
    for suffix in ["", "-wal", "-shm"] {
        let source = if suffix.is_empty() {
            db_path.to_path_buf()
        } else {
            let mut path = db_path.as_os_str().to_os_string();
            path.push(suffix);
            std::path::PathBuf::from(path)
        };
        if !source.is_file() {
            continue;
        }
        reject_symlink_if_exists(&source)?;
        let file_name = source
            .file_name()
            .ok_or_else(|| format!("无法解析 WorkBuddy 数据库文件名: {}", source.display()))?;
        std::fs::copy(&source, backup_root.join(file_name)).map_err(|e| {
            format!(
                "备份 WorkBuddy 会话数据库失败: path={}, error={}",
                source.display(),
                e
            )
        })?;
    }
    Ok(())
}

/// `space_id` 列的取值转文本（仅用于日志与「是否原本非空」判定）。
///
/// 不同 WorkBuddy 版本的 `sessions.space_id` / `spaces.id` 可能是 TEXT（UUID）也可能是
/// INTEGER；按 `String` 硬读会在 INTEGER 库上报 `InvalidColumnType` 并让整次切号失败，
/// 所以这里按值类型宽容转换，非文本/非数值一律当 `None`。
fn space_id_text(value: Option<rusqlite::types::Value>) -> Option<String> {
    let text = match value? {
        rusqlite::types::Value::Text(text) => text,
        rusqlite::types::Value::Integer(number) => number.to_string(),
        rusqlite::types::Value::Real(number) => number.to_string(),
        _ => return None,
    };
    Some(text).filter(|value| !value.trim().is_empty())
}

/// 读某张表的列名集合（小写）；表不存在或读失败 → `None`。
fn table_column_names(
    connection: &rusqlite::Connection,
    table: &str,
) -> Option<std::collections::HashSet<String>> {
    let exists: bool = connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)",
            [table],
            |row| row.get(0),
        )
        .ok()?;
    if !exists {
        return None;
    }
    let mut statement = connection.prepare(&format!("PRAGMA table_info({})", table)).ok()?;
    let rows = statement
        .query_map([], |row| row.get::<_, String>(1))
        .ok()?;
    let mut names = std::collections::HashSet::new();
    for row in rows.flatten() {
        names.insert(row.to_ascii_lowercase());
    }
    Some(names)
}

/// 目标账号 space 重绑子查询（`?1` = 目标 uid，`?3` = 规范化后的 `cwd`）。
///
/// 对齐 WorkDaddy `daemon.js::copiedSessionSpaceValue`（5359-5387）：
/// - 只在**目标账号**（`spaces.user_id = ?1`）里找；
/// - `status = 'active'` 且未删除（有 `transport` 列时还要求 `local`）；
/// - `primary_folder_path` / `create_folder_path` / `space_folders.path` 任一与 `cwd` 规范化后相等；
/// - **必须唯一匹配**（`COUNT(*) = 1`）才绑定，0 个或多个匹配一律 `NULL`
///   —— 绝不保留源账号的 space id（那会变成跨属主悬空引用）；
/// - `cwd` 为空（`?3 = ''`）时不绑定。
///
/// 库结构不支持（没有 `sessions.space_id` / `spaces` 表 / 必需列）→ 返回 `None`，
/// 调用方退化为「只改 user_id」，与本轮之前的行为一致。
fn space_rebind_subquery(
    connection: &rusqlite::Connection,
    sessions_columns: &std::collections::HashSet<String>,
) -> Option<String> {
    if !sessions_columns.contains("space_id") {
        return None;
    }
    let spaces = table_column_names(connection, "spaces")?;
    for required in [
        "id",
        "user_id",
        "status",
        "deleted_at",
        "primary_folder_path",
        "create_folder_path",
    ] {
        if !spaces.contains(required) {
            return None;
        }
    }
    let folders = table_column_names(connection, "space_folders")
        .filter(|columns| columns.contains("space_id") && columns.contains("path"));
    // Windows 路径大小写不敏感（参考侧同样按平台加 COLLATE NOCASE）
    let collate = if cfg!(windows) { " COLLATE NOCASE" } else { "" };
    let normalize = |expression: &str| {
        format!(
            "rtrim(replace(trim({}), char(92), '/'), '/')",
            expression
        )
    };

    let mut sql = String::from(
        "SELECT CASE WHEN COUNT(*) = 1 THEN MIN(s.id) END FROM spaces AS s \
         WHERE s.user_id = ?1 \
         AND s.status = 'active' \
         AND (s.deleted_at IS NULL OR s.deleted_at < 0) \
         AND ?3 <> ''",
    );
    if spaces.contains("transport") {
        sql.push_str(" AND (s.transport IS NULL OR s.transport = 'local')");
    }
    sql.push_str(&format!(
        " AND ({} = ?3{} OR {} = ?3{}",
        normalize("s.primary_folder_path"),
        collate,
        normalize("s.create_folder_path"),
        collate,
    ));
    if folders.is_some() {
        sql.push_str(&format!(
            " OR EXISTS (SELECT 1 FROM space_folders AS f \
             WHERE f.space_id = s.id AND {} = ?3{})",
            normalize("f.path"),
            collate,
        ));
    }
    sql.push(')');
    Some(sql)
}

#[cfg(test)]
#[path = "database_space_tests.rs"]
mod space_tests;
