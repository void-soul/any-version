use super::*;

// ─── 删除会话（数据库记录 + 本地文件） ───

/// 删除会话的结果报告。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuddySessionDeleteReport {
    /// 数据库中删除的记录数（vscdb 键 / sessions 行）
    pub db_deleted: usize,
    /// 删除的 history 会话目录数
    pub history_dirs_removed: usize,
    /// 删除的辅助目录数（check-point 等 5 类）
    pub auxiliary_dirs_removed: usize,
    /// WorkBuddy 5.x 删除的正文项数（`projects/<hash>/<id>.jsonl` 与 `<id>/`、工作区快照、
    /// tasks、file-history、artifact-index）
    pub files_removed: usize,
    /// 非致命错误（如文件被客户端占用），不中断整体删除
    pub errors: Vec<String>,
    /// 数据库快照备份失败且用户尚未放行 —— 前端据此弹「继续永久删除」
    pub backup_failed: bool,
    /// 备份失败时签发的放行令牌（5 分钟有效，绑定本次删除范围）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backup_failure_token: Option<String>,
}

/// 删除指定会话：数据库记录 + 本地会话文件（**正文一起删，不留孤儿**）。
///
/// 顺序对齐 WorkDaddy `/api/sessions/delete`：**先删可重试的文件，最后删数据库记录**。
/// - WorkBuddy 5.x：`projects/<hash>/<id>.jsonl` 与 `<id>/`、`workspace/sessions/<id>`、
///   `tasks/<id>`、`file-history/<id>`、`artifact-index/<id>.json`，外加 `app/sessions.json`
///   里的列表缓存条目（不清缓存，客户端会把刚删的会话"复活"）；
/// - CodeBuddy CN：`<uid>/<IDE>/<uid>/history/<workspace>/<id>/` 与 5 类辅助目录 + index.json 条目。
///
/// 文件删不掉时**保留该会话的数据库记录**（它是重试锚点），错误进 `errors` 由界面展示。
/// 调用方（`buddy_delete_sessions`）会先占切号闸，避免会话同步 worker 把刚删的行写回。
pub fn delete_sessions(
    platform: &str,
    conversation_ids: &[String],
    backup_failure_token: Option<&str>,
) -> Result<BuddySessionDeleteReport, String> {
    let ids: Vec<String> = conversation_ids
        .iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    if ids.is_empty() {
        return Err("未指定要删除的会话".to_string());
    }
    for id in &ids {
        crate::commands::buddy::session_transfer::codebuddy::validate_conversation_id(id)?;
    }
    // 放行令牌绑定「平台 + 本批 id」：换一批会话或换平台都验不过
    let fingerprint = range_fingerprint(platform, &ids);
    eprintln!(
        "[Buddy 删除放行] 删除请求: platform={}, 会话数={}, 范围指纹 {}…, 携带令牌={}",
        platform,
        ids.len(),
        fingerprint.get(..8).unwrap_or(&fingerprint),
        backup_failure_token.is_some()
    );
    match platform {
        "workbuddy" => delete_workbuddy_sessions(&ids, backup_failure_token, &fingerprint),
        "codebuddy-cn" | "codebuddy_cn" => {
            delete_codebuddy_sessions(&ids, backup_failure_token, &fingerprint)
        }
        other => Err(format!("未知平台: {}", other)),
    }
}

/// 当前登录账号的 uid（会话文件按 uid 落盘）。
pub(super) fn current_platform_uid(
    platform: crate::commands::buddy::models::BuddyPlatform,
) -> Option<String> {
    let accounts = crate::commands::buddy::store::list_accounts(platform);
    let current_id = crate::commands::buddy::store::get_current_account_id(platform).or_else(
        || match platform {
            crate::commands::buddy::models::BuddyPlatform::Workbuddy => {
                crate::commands::buddy::workbuddy::resolve_current_account_id(platform, &accounts)
            }
            crate::commands::buddy::models::BuddyPlatform::CodebuddyCn => {
                crate::commands::buddy::codebuddy_cn::resolve_current_account_id(&accounts)
            }
        },
    )?;
    accounts
        .iter()
        .find(|a| a.id == current_id)
        .and_then(|a| a.uid.clone())
        .map(|u| u.trim().to_string())
        .filter(|u| !u.is_empty())
}

pub(super) fn delete_codebuddy_sessions(
    ids: &[String],
    backup_failure_token: Option<&str>,
    fingerprint: &str,
) -> Result<BuddySessionDeleteReport, String> {
    let user_data_dir = crate::commands::buddy::codebuddy_cn::default_data_dir()
        .ok_or_else(|| "无法定位 CodeBuddy CN 数据目录".to_string())?;
    let extension_data_dir =
        crate::commands::buddy::session_transfer::codebuddy::codebuddy_extension_data_dir().ok();
    let mut report = BuddySessionDeleteReport::default();
    delete_codebuddy_sessions_at_with_token(
        &user_data_dir,
        extension_data_dir.as_deref(),
        ids,
        backup_failure_token,
        fingerprint,
        &mut report,
    );
    Ok(report)
}

/// CN 删除核心（路径参数化以便测试）。
///
/// 顺序对齐 WorkDaddy `daemon.js` `/api/sessions/delete`：**先删可重试的正文文件，最后删数据库键**。
/// 正文没删干净就保留记录 —— 记录是重试锚点，否则会留下"列表里没了、磁盘上还在"的孤儿正文。
///
/// **必须扫描所有账号目录，不能只删当前账号**（2026-10-19 真机实证）：会话合并会把同一条会话复制进
/// 多个账号目录（实测一条 `e:/pro/my/life` 的会话在 14 个账号目录里都有 `history/<hash>/<id>/` 与
/// index.json 条目）。只删当前账号，另外 13 份会在切到那些账号后"复活"。
/// 这就是 WorkDaddy `collectLineageMembersForDelete` 的等价物 —— 我们的同源副本不是 `meta.autoCopy`
/// 链，而是"同一 id 落在多个账号目录"。
#[cfg(test)]
pub(super) fn delete_codebuddy_sessions_at(
    user_data_dir: &Path,
    extension_data_dir: Option<&Path>,
    ids: &[String],
    report: &mut BuddySessionDeleteReport,
) {
    delete_codebuddy_sessions_at_with_token(
        user_data_dir,
        extension_data_dir,
        ids,
        None,
        "",
        report,
    );
}

/// CN 删除核心（带「备份失败放行令牌」）。
///
/// 备份失败时：带有效令牌（用户已显式确认）→ 记日志后继续删；否则回 `backupFailed` +
/// 新令牌并中止（fail-closed）。回给前端的文案**不带**底层细节（避免本机绝对路径外泄）。
pub(super) fn delete_codebuddy_sessions_at_with_token(
    user_data_dir: &Path,
    extension_data_dir: Option<&Path>,
    ids: &[String],
    backup_failure_token: Option<&str>,
    fingerprint: &str,
    report: &mut BuddySessionDeleteReport,
) {
    // 0) 删除前先给 vscdb 做快照（对齐 WorkDaddy `backupBeforeDelete`），失败即中止
    //    —— 除非用户带有效令牌显式放行。
    let db_path = user_data_dir.join("codebuddy-sessions.vscdb");
    if !ids.is_empty() && db_path.is_file() {
        if let Err(error) = backup_before_delete(&db_path, user_data_dir, "codebuddy-cn", ids.len())
        {
            if backup_failure_token
                .map(|token| verify_backup_failure_token(token, fingerprint))
                .unwrap_or(false)
            {
                eprintln!(
                    "[Buddy Sessions] 会话数据库备份失败，用户已确认继续删除（codebuddy-cn）: {}",
                    error
                );
            } else {
                report.backup_failed = true;
                report.backup_failure_token = Some(issue_backup_failure_token(fingerprint));
                report.errors.push(
                    "会话数据库备份失败，已中止删除（未删除任何正文与数据库记录）".to_string(),
                );
                return;
            }
        } else {
            eprintln!(
                "[Buddy 删除放行] 会话数据库快照备份成功（codebuddy-cn），继续删除 {} 个会话",
                ids.len()
            );
        }
    }

    let files_ok = match extension_data_dir {
        Some(dir) => delete_session_files_in_extension(dir, ids, report),
        None => {
            // 定位不到扩展数据目录时，一行正文都没删 —— 不能当成删干净了
            report.errors.push(
                "未能定位 CodeBuddy 扩展数据目录，会话正文未删除，已保留数据库记录以便重试"
                    .to_string(),
            );
            false
        }
    };
    if !files_ok {
        report
            .errors
            .push("会话正文未能全部删除，已保留数据库记录以便重试".to_string());
        return;
    }
    if db_path.is_file() {
        delete_vscdb_session_keys(&db_path, ids, report);
    }
}
