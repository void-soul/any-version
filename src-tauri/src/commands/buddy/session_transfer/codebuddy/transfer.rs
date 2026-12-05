use super::*;

pub(super) fn transfer_local_sessions(
    user_data_dir: &Path,
    source_uid: &str,
    target_uid: &str,
    progress: TransferProgress,
) -> Result<SessionTransferReport, String> {
    validate_uid(source_uid)?;
    validate_uid(target_uid)?;
    if source_uid == target_uid {
        return Ok(SessionTransferReport::default());
    }

    let _guard = TRANSFER_LOCK
        .lock()
        .map_err(|_| "CodeBuddy CN 本地会话合并正在进行，请稍后重试".to_string())?;

    let extension_data_dir = codebuddy_extension_data_dir()?;
    let backup_root = crate::commands::buddy::session_transfer::prepare_backup_root(
        BACKUP_PLATFORM_LABEL,
        target_uid,
    )?;

    let mut report = SessionTransferReport::default();
    // 上次同步基线（目标账号维度）：用于"只处理有变化的会话"与"两侧都改过即冲突"的判定。
    let baseline =
        crate::commands::buddy::session_sync::load_baseline(BACKUP_PLATFORM_LABEL, target_uid);
    let mut tracker = SyncTracker::new(baseline);
    let mut pending_conflicts: Vec<PendingConflict> = Vec::new();

    // ── 接管目标账号的会话目录（共享根已建立时）──
    // 客户端给新账号首次登录时会建一套真实目录。不在这里先换成链接，下面的复制分支
    // 就会把整份共享会话搬给这个账号，共享模式当场退化成「每个账号一份副本」。
    // 接管只把共享根缺少的会话并进去，幂等；共享根为空（用户没启用共享）时返回 false，
    // 走原来的逐会话合并逻辑。
    if ensure_shared_target(&extension_data_dir, target_uid)? {
        eprintln!(
            "[Buddy CN Transfer] 账号 {} 接入共享会话目录（只并独有会话，其余只建链接）",
            target_uid
        );
    }

    // ── 共享目录模式（junction / symlink）──
    // 所有账号读写同一份会话数据，切号不需要复制；而且 `replace_dir_atomic` 的
    // 「临时目录 + rename」会把链接物化成真实目录（2026-10-20 真机实证）。
    // 这里只改 vscdb 归属：客户端按 `userId` 过滤列表。
    //
    // **必须收敛全部记录**（2026-12-05 真机故障）：只 remap `source_uid` 那一批时，
    // 共享根里其它账号创建的会话在 vscdb 中仍归属旧 uid，切号后客户端按 `userId` 过滤
    // 就把它们全部隐藏 —— 文件都在、列表里消失。实测 396 条记录只归属 3 个 uid，
    // 共享根 509 个会话目录中 148 个在 UI 上不可见。
    if target_sessions_shared(&extension_data_dir, target_uid) {
        // 先把所有账号的私有会话并进共享根：vscdb 收敛会把全部记录改成目标 uid，
        // 正文不在共享根的记录会变成「有记录无正文」（2026-12-05 真机：c0bee1b9 43 条）。
        let adopted = adopt_all_accounts_into_shared(&extension_data_dir, &shared_sessions_root())?;
        if adopted > 0 {
            eprintln!(
                "[Buddy CN Transfer] 共享模式补接管完成: 并入共享根独有会话 {} 条",
                adopted
            );
        }
        report.updated_session_rows = reassign_all_session_vscdb_user_id(
            &user_data_dir.join("codebuddy-sessions.vscdb"),
            target_uid,
            &backup_root,
        )?;
        // 客户端 1.122.1+ 的会话列表只读 catalog 库（`~/.codebuddy/codebuddy.db`），
        // vscdb 只是 legacy index。共享模式下所有账号共用同一批 conversationId，
        // 而 catalog 的 `id` 是全局主键 —— 靠官方 marker 重新导入会被 `existing.userId !== target` 全部 skip
        // （2026-12-04 真机：importable=243 inserted=0 skipped=243），所以这里直接收敛 catalog 归属。
        note_vscdb_ownership_changed(
            target_uid,
            report.updated_session_rows,
            true,
            &backup_root,
        );
        let (summary, next_baseline) = tracker.finish();
        crate::commands::buddy::session_sync::save_baseline(
            BACKUP_PLATFORM_LABEL,
            target_uid,
            &next_baseline,
        );
        crate::commands::buddy::session_sync::save_pending_conflicts(
            BACKUP_PLATFORM_LABEL,
            target_uid,
            &pending_conflicts,
        );
        report.sync = summary;
        eprintln!(
            "[Buddy CN Transfer] 目标账号 {} 的会话目录是共享链接，跳过复制（全部 session 记录收敛到 userId={}，共 {} 条）",
            target_uid, target_uid, report.updated_session_rows
        );
        return Ok(report);
    }

    report.scanned_workspaces = sync_history_between_accounts(
        &extension_data_dir,
        source_uid,
        target_uid,
        &backup_root,
        progress,
        &mut tracker,
        &mut pending_conflicts,
        ConflictPolicy::Resolvable,
    )?;
    // 置顶携带：读源账号 catalog 的 pinned / pinned_at，注入 vscdb 记录（非共享模式）。
    // 读失败只记日志 —— pin 是锦上添花，不能因此阻断切号。
    let source_pins = match super::catalog_ownership::read_catalog_pins(source_uid) {
        Ok(pins) => {
            eprintln!(
                "[Buddy CN Transfer] 读取源账号 catalog 置顶状态: source_uid={}, 置顶 {} 条",
                source_uid,
                pins.len()
            );
            pins
        }
        Err(error) => {
            eprintln!(
                "[Buddy CN Transfer] 读取源账号 catalog 置顶状态失败（跳过 pin 携带）: {}",
                error
            );
            std::collections::HashMap::new()
        }
    };
    report.updated_session_rows = remap_session_vscdb_user_id_with_pins(
        &user_data_dir.join("codebuddy-sessions.vscdb"),
        source_uid,
        target_uid,
        &backup_root,
        &source_pins,
    )?;
    // 非共享模式：每账号各自 conversationId，导入不会撞主键，走官方 marker 重新导入即可。
    note_vscdb_ownership_changed(
        target_uid,
        report.updated_session_rows,
        false,
        &backup_root,
    );
    if report.updated_session_rows > 0 {
        // 这是整库汇总行（id 为空），不归属任何工作区，显式给 None，
        // 免得继承到别处设定的「当前工作区」上下文
        tracker.record_in(
            "",
            "codebuddy-sessions.vscdb",
            SessionSyncStatus::Copied,
            "remappedRows",
            None,
            None,
        );
    }

    let (summary, next_baseline) = tracker.finish();
    crate::commands::buddy::session_sync::save_baseline(
        BACKUP_PLATFORM_LABEL,
        target_uid,
        &next_baseline,
    );
    // 冲突落盘（空列表 = 清掉旧文件）：切换结束后用户仍可逐条裁决
    crate::commands::buddy::session_sync::save_pending_conflicts(
        BACKUP_PLATFORM_LABEL,
        target_uid,
        &pending_conflicts,
    );
    report.sync = summary;

    eprintln!(
        "[Buddy CN Transfer] 合并完成: source_uid={}, target_uid={}, workspaces={}, sessions={}, copied={}, skipped={}, conflict={}, partial={}, failed={}, db_rows={}",
        source_uid,
        target_uid,
        report.scanned_workspaces,
        report.sync.total,
        report.sync.copied,
        report.sync.skipped,
        report.sync.conflict,
        report.sync.partial,
        report.sync.failed,
        report.updated_session_rows
    );

    Ok(report)
}

pub(crate) fn codebuddy_extension_data_dir() -> Result<std::path::PathBuf, String> {
    let home = dirs::home_dir().ok_or_else(|| "无法获取用户主目录".to_string())?;
    #[cfg(target_os = "windows")]
    let root = home
        .join("AppData")
        .join("Local")
        .join("CodeBuddyExtension")
        .join("Data");
    #[cfg(target_os = "macos")]
    let root = home
        .join("Library")
        .join("Application Support")
        .join("CodeBuddyExtension")
        .join("Data");
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    let root = home
        .join(".local")
        .join("share")
        .join("CodeBuddyExtension")
        .join("Data");
    Ok(root)
}
