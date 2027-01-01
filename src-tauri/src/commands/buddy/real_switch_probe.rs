//! 真机切号往返验证（**默认不跑**，会改本机 CodeBuddy CN 登录态与会话归属）。
//!
//! 跑法：`cargo test --no-default-features --lib -- --ignored buddy::real_switch_probe --nocapture`
//!
//! 前置：**CodeBuddy CN 客户端必须已退出**（`ensure_not_running` 会拦，我们不代关）。
//!
//! 验证的是 2026-12-05 修的两个同源缺陷：
//! 1. 共享模式下切号必须把**全部** `session:*` 记录收敛到目标 uid（否则 509 个会话目录里
//!    绝大多数在 UI 上消失 —— 真机基线：396 条记录只归属 3 个 uid）；
//! 2. 切号往返后记录数不能变（会话记录不丢），且能切回原账号。
//!
//! 纪律：**先备份再动**。备份目录打印在日志里，出问题可整目录拷回。

use super::*;
use std::collections::BTreeMap;

/// 读 `session:*` 记录的 userId 分布（只读打开，不写）。
fn session_ownership() -> Vec<(String, usize)> {
    let db = codebuddy_cn::default_data_dir()
        .expect("CN 数据目录")
        .join("codebuddy-sessions.vscdb");
    let conn =
        rusqlite::Connection::open_with_flags(&db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .unwrap_or_else(|e| panic!("打开 {} 失败：{e}", db.display()));
    let mut statement = conn
        .prepare("SELECT value FROM ItemTable WHERE key LIKE 'session:%'")
        .expect("准备查询");
    let rows = statement
        .query_map([], |row| row.get::<_, String>(0))
        .expect("查询");
    let mut map: BTreeMap<String, usize> = BTreeMap::new();
    for row in rows {
        let raw = row.expect("读行");
        let uid = serde_json::from_str::<serde_json::Value>(&raw)
            .ok()
            .and_then(|v| v.get("userId").and_then(|u| u.as_str()).map(str::to_string))
            .unwrap_or_else(|| "(空/缺失)".to_string());
        *map.entry(uid).or_default() += 1;
    }
    map.into_iter().collect()
}

fn total(ownership: &[(String, usize)]) -> usize {
    ownership.iter().map(|(_, count)| *count).sum()
}

/// 与 `session_ownership` 的 key 口径一致：uid 缺失归到 `(空/缺失)`。
fn uid_label(account: &BuddyAccount) -> String {
    account.uid.as_deref().unwrap_or("(空/缺失)").to_string()
}

/// 备份会被切号改动的 CN 状态文件，返回备份目录。
fn backup_cn_state() -> std::path::PathBuf {
    let data_dir = codebuddy_cn::default_data_dir().expect("CN 数据目录");
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let backup = std::env::temp_dir().join(format!("kira-cn-switch-backup-{stamp}"));
    std::fs::create_dir_all(&backup).expect("建备份目录");
    for name in [
        "codebuddy-sessions.vscdb",
        "codebuddy-sessions.vscdb-wal",
        "codebuddy-sessions.vscdb-shm",
        "User/globalStorage/state.vscdb",
        "User/globalStorage/state.vscdb-wal",
        "User/globalStorage/state.vscdb-shm",
        "globalStorage/state.vscdb",
        "state.vscdb",
    ] {
        let source = data_dir.join(name);
        if source.is_file() {
            let target = backup.join(name.replace('/', "__"));
            std::fs::copy(&source, &target)
                .unwrap_or_else(|e| panic!("备份 {} 失败：{e}", source.display()));
            eprintln!("[switch] 已备份 {name}");
        }
    }
    backup
}

/// 走一遍切号链路（与 `buddy_switch_account` 同序，去掉 AppHandle 进度事件）。
fn switch_to(platform: BuddyPlatform, account: &BuddyAccount) -> Result<(), String> {
    store::ensure_switch_snapshot_current(platform, account)?;
    client_process::ensure_not_running(platform)?;
    let report = session_transfer::transfer_on_switch(platform, account, None)?;
    if let Some(report) = &report {
        eprintln!(
            "[switch] 合并报告: 新增={} 替换={} 重映射记录={} 扫描工作区={} 会话总数={} 已同步={} 跳过={} 冲突={} 部分失败={} 失败={} 无变化={}",
            report.added_conversations,
            report.replaced_conversations,
            report.updated_session_rows,
            report.scanned_workspaces,
            report.sync.total,
            report.sync.copied,
            report.sync.skipped,
            report.sync.conflict,
            report.sync.partial,
            report.sync.failed,
            report.sync.unchanged
        );
    } else {
        eprintln!("[switch] 本次无会话合并（来源与目标相同或来源未知）");
    }
    let prepared = codebuddy_cn::PreparedSwitch::prepare(account)?;
    let message = prepared.commit(|| None)?;
    eprintln!("[switch] commit: {message}");
    store::record_switch_usage(platform, account)?;
    store::set_current_account_id(platform, Some(&account.id))?;
    workbuddy::sync_twoapi_after_switch(platform);
    Ok(())
}

#[test]
#[ignore = "真机：会改 CodeBuddy CN 登录态与会话归属，需客户端已退出"]
fn cn_switch_round_trip_converges_all_session_ownership() {
    let platform = BuddyPlatform::CodebuddyCn;
    if let Err(error) = client_process::ensure_not_running(platform) {
        panic!("前置未满足（先退出 CodeBuddy CN 客户端）：{error}");
    }
    let accounts = store::list_accounts(platform);
    eprintln!(
        "[switch] CN 账号 {} 个：{}",
        accounts.len(),
        accounts
            .iter()
            .map(|a| format!("{}（uid={}）", a.display_name(), uid_label(a)))
            .collect::<Vec<_>>()
            .join("、")
    );
    assert!(accounts.len() >= 2, "至少要两个 CN 账号才能往返验证");

    let original_id = store::get_current_account_id(platform).expect("读取当前账号");
    let original = store::load_account(platform, &original_id).expect("加载原账号");
    let other = accounts
        .iter()
        .find(|a| a.id != original_id)
        .expect("另一个账号")
        .clone();
    eprintln!(
        "[switch] 原账号={}（uid={}） → 目标={}（uid={}）",
        original.display_name(),
        uid_label(&original),
        other.display_name(),
        uid_label(&other)
    );

    let backup = backup_cn_state();
    eprintln!("[switch] 备份目录：{}", backup.display());

    let baseline = session_ownership();
    eprintln!(
        "[switch] 基线归属：{baseline:?}（共 {} 条）",
        total(&baseline)
    );

    // ── 切到另一个账号 ──
    switch_to(platform, &other).expect("切到另一个账号");
    let after = session_ownership();
    eprintln!(
        "[switch] 切到目标后归属：{after:?}（共 {} 条）",
        total(&after)
    );
    assert!(
        after.iter().all(|(uid, _)| *uid == uid_label(&other)),
        "共享模式必须把全部 session:* 收敛到目标 uid，实际：{after:?}"
    );
    assert_eq!(
        total(&after),
        total(&baseline),
        "切号不能丢会话记录（基线 {} → 现在 {}）",
        total(&baseline),
        total(&after)
    );

    // ── 切回原账号 ──
    switch_to(platform, &original).expect("切回原账号");
    let back = session_ownership();
    eprintln!(
        "[switch] 切回原账号后归属：{back:?}（共 {} 条）",
        total(&back)
    );
    assert!(
        back.iter().all(|(uid, _)| *uid == uid_label(&original)),
        "切回后必须全部归属原账号，实际：{back:?}"
    );
    assert_eq!(
        total(&back),
        total(&baseline),
        "往返后记录数必须与基线一致（基线 {} → 现在 {}）",
        total(&baseline),
        total(&back)
    );
    assert_eq!(
        store::get_current_account_id(platform).as_deref(),
        Some(original_id.as_str()),
        "当前账号标记应回到原账号"
    );
    eprintln!(
        "[switch] ✅ 往返通过；如需回滚，备份目录：{}",
        backup.display()
    );
}
