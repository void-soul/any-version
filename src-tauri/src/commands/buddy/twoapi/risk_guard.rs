//! 2API 上游风控熔断（2026-12-22 安全加固）。
//!
//! 背景：上游正在收紧对非官方客户端的识别与拦截（渠道校验、账号限制、限流）。
//! 2API 一旦撞上 `11128`（channel_check）、`11140`（account_banned）、
//! 403 网关拦截页（waf_block）或 `429`（rate_limit），客户端重试会继续打同一账号，
//! 把警告推成封禁。因此连续命中时自动暂停 2API 请求一段时间：
//! - 连续 [`RISK_THRESHOLD`] 次风控类最终失败 → 暂停 [`BASE_PAUSE_MS`]（10 分钟）；
//! - 到期后再次触发按 2 倍指数退避（10m → 20m → 40m …），封顶 [`MAX_PAUSE_MS`]
//!   （6 小时）；
//! - 任一上游成功响应清零连续计数；暂停到期后的成功同时清零退避级别；
//! - 停用 2API 或切换账号清空熔断状态；同一账号 token 刷新不清空。

use std::sync::{LazyLock, Mutex};

use super::keepalive_window::now_ms;

/// 连续多少次风控类最终失败后触发暂停。
pub(crate) const RISK_THRESHOLD: u32 = 3;
/// 首次暂停时长（10 分钟）。
pub(crate) const BASE_PAUSE_MS: u64 = 10 * 60 * 1000;
/// 指数退避上限（6 小时）。
pub(crate) const MAX_PAUSE_MS: u64 = 6 * 60 * 60 * 1000;
const MAX_LEVEL: u32 = 6;

/// 面板/状态读取的熔断快照。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct PauseSnapshot {
    pub paused: bool,
    pub paused_until_ms: Option<u64>,
    pub pause_reason: Option<String>,
    pub consecutive_risk_signals: u32,
    pub pause_count: u32,
}

/// 纯状态机（便于单测）：不含时钟与全局锁。
#[derive(Debug, Default)]
struct RiskGuard {
    consecutive: u32,
    /// 指数退避级别：每次触发暂停 +1，暂停到期后成功时归零。
    pause_level: u32,
    /// 累计暂停次数（面板展示「第 N 次暂停」）。
    pause_total: u32,
    paused_until_ms: u64,
    reason: Option<String>,
    last_account: String,
}

impl RiskGuard {
    fn pause_duration_ms(&self) -> u64 {
        let factor = 1u64 << self.pause_level.min(MAX_LEVEL);
        BASE_PAUSE_MS.saturating_mul(factor).min(MAX_PAUSE_MS)
    }

    fn snapshot(&self, now: u64) -> PauseSnapshot {
        let paused = self.paused_until_ms > now;
        PauseSnapshot {
            paused,
            paused_until_ms: paused.then_some(self.paused_until_ms),
            pause_reason: paused.then(|| self.reason.clone().unwrap_or_default()),
            consecutive_risk_signals: self.consecutive,
            pause_count: self.pause_total,
        }
    }

    /// 记录一次风控类最终失败；返回 `Some(暂停时长)` 表示本次触发暂停。
    fn observe_risk(&mut self, signal: &str, now: u64) -> Option<u64> {
        if self.paused_until_ms > now {
            return None;
        }
        self.consecutive = self.consecutive.saturating_add(1);
        if self.consecutive < RISK_THRESHOLD {
            return None;
        }
        self.consecutive = 0;
        let duration = self.pause_duration_ms();
        self.paused_until_ms = now.saturating_add(duration);
        self.reason = Some(signal.to_string());
        self.pause_total = self.pause_total.saturating_add(1);
        self.pause_level = (self.pause_level + 1).min(MAX_LEVEL);
        Some(duration)
    }

    fn observe_success(&mut self, now: u64) {
        self.consecutive = 0;
        // 暂停期间的在途请求成功不清除暂停；暂停到期后的成功才把退避级别归零。
        if self.paused_until_ms <= now {
            self.pause_level = 0;
        }
    }

    fn reset_for_account(&mut self, uid: &str) {
        if self.last_account != uid {
            self.consecutive = 0;
            self.pause_level = 0;
            self.paused_until_ms = 0;
            self.reason = None;
            self.pause_total = 0;
            self.last_account = uid.to_string();
        }
    }
}

// ─── 全局状态与对外接口 ───

/// 风控信号的中文说明（面板/错误提示用）。
pub(crate) fn signal_label(signal: &str) -> &str {
    match signal {
        "channel_check" => "渠道校验拦截",
        "account_banned" => "账号受限/封禁提示",
        "waf_block" => "网关拦截",
        "rate_limit" => "限流",
        other => other,
    }
}

/// 上游失败类别（`UpstreamErrorKind::as_str`）→ 风控信号；非风控类返回 `None`。
pub(crate) fn risk_signal_for_failure_kind(kind: &str) -> Option<&'static str> {
    match kind {
        "channel_check" => Some("channel_check"),
        "account_banned" => Some("account_banned"),
        "waf_block" => Some("waf_block"),
        "rate_limit" => Some("rate_limit"),
        _ => None,
    }
}

/// 返回给 2API 客户端的风险提示（原样透传上游错误，只追加一行说明）。
pub(crate) fn failure_hint(kind: &str) -> Option<String> {
    let signal = risk_signal_for_failure_kind(kind)?;
    Some(format!(
        "2API 风控提示：上游返回{}（{}）。请立即停止 2API 调用并在官方客户端确认账号状态；连续 {} 次风控信号将自动暂停 2API。",
        signal_label(signal),
        signal,
        RISK_THRESHOLD
    ))
}

fn pause_message_for(snapshot: &PauseSnapshot, now: u64) -> Option<String> {
    if !snapshot.paused {
        return None;
    }
    let until = snapshot.paused_until_ms.unwrap_or(now);
    let remaining_minutes = ((until.saturating_sub(now) + 59_999) / 60_000).max(1);
    let reason = snapshot.pause_reason.as_deref().unwrap_or("unknown");
    Some(format!(
        "2API 已暂停：连续 {RISK_THRESHOLD} 次上游风控信号（{} / {reason}），冷却剩余约 {remaining_minutes} 分钟。请停用 2API 并到官方客户端确认账号状态。",
        signal_label(reason)
    ))
}

static GUARD: LazyLock<Mutex<RiskGuard>> = LazyLock::new(|| Mutex::new(RiskGuard::default()));

fn lock() -> std::sync::MutexGuard<'static, RiskGuard> {
    GUARD.lock().unwrap_or_else(|error| error.into_inner())
}

/// 当前熔断快照（面板状态轮询用）。
pub(crate) fn snapshot() -> PauseSnapshot {
    let now = now_ms() as u64;
    let guard = lock();
    guard.snapshot(now)
}

/// 闸门：暂停中返回给调用方的 503 错误文案。
pub(crate) fn pause_message() -> Option<String> {
    let now = now_ms() as u64;
    let snapshot = lock().snapshot(now);
    pause_message_for(&snapshot, now)
}

/// 记录一次上游请求最终结果：成功清零计数；`risk_signal = Some(..)` 计入熔断。
pub(crate) fn observe(success: bool, risk_signal: Option<&str>) {
    let now = now_ms() as u64;
    if success {
        lock().observe_success(now);
        return;
    }
    let Some(signal) = risk_signal else {
        return;
    };
    let tripped = lock().observe_risk(signal, now);
    if let Some(duration) = tripped {
        eprintln!(
            "[2api] 上游风控信号连续 {RISK_THRESHOLD} 次（{signal}），暂停 2API 请求 {} 分钟",
            duration / 60_000
        );
    }
}

/// 停用 2API 时清空熔断/退避状态。
pub(crate) fn reset() {
    *lock() = RiskGuard::default();
}

/// 启动会话：清空历史状态并把当前账号记为归属账号。
pub(crate) fn reset_for_session(uid: &str) {
    let mut guard = lock();
    *guard = RiskGuard::default();
    guard.last_account = uid.trim().to_string();
}

/// 切换账号时清空（同一账号的 token 刷新保留暂停，避免刷新绕过冷却）。
pub(crate) fn reset_for_account(uid: &str) {
    lock().reset_for_account(uid.trim());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_consecutive_signals_pause_ten_minutes() {
        let mut guard = RiskGuard::default();
        assert!(guard.observe_risk("channel_check", 1_000).is_none());
        assert!(guard.observe_risk("rate_limit", 2_000).is_none());
        let duration = guard
            .observe_risk("account_banned", 3_000)
            .expect("第三次触发暂停");
        assert_eq!(duration, BASE_PAUSE_MS);
        let snapshot = guard.snapshot(3_000);
        assert!(snapshot.paused);
        assert_eq!(snapshot.paused_until_ms, Some(3_000 + BASE_PAUSE_MS));
        assert_eq!(snapshot.pause_reason.as_deref(), Some("account_banned"));
        assert_eq!(snapshot.pause_count, 1);
        assert!(
            !guard.snapshot(3_000 + BASE_PAUSE_MS).paused,
            "到期边界应解除暂停"
        );
    }

    #[test]
    fn pause_backoff_doubles_and_caps_at_max() {
        let mut guard = RiskGuard::default();
        let mut now = 0u64;
        let mut durations = Vec::new();
        for _ in 0..8 {
            let mut last = None;
            for _ in 0..RISK_THRESHOLD {
                now += 1;
                last = guard.observe_risk("channel_check", now);
            }
            let duration = last.expect("每轮应触发暂停");
            durations.push(duration);
            now = guard.paused_until_ms + 1;
        }
        assert_eq!(
            &durations[..3],
            &[BASE_PAUSE_MS, BASE_PAUSE_MS * 2, BASE_PAUSE_MS * 4]
        );
        assert!(durations.iter().all(|d| *d <= MAX_PAUSE_MS));
        assert_eq!(*durations.last().unwrap(), MAX_PAUSE_MS);
        assert_eq!(guard.snapshot(now).pause_count, 8);
    }

    #[test]
    fn success_resets_consecutive_and_expired_level() {
        let mut guard = RiskGuard::default();
        guard.observe_risk("rate_limit", 1);
        guard.observe_risk("rate_limit", 2);
        guard.observe_success(3);
        assert_eq!(guard.snapshot(3).consecutive_risk_signals, 0);
        assert!(guard.observe_risk("rate_limit", 4).is_none());
        assert!(guard.observe_risk("rate_limit", 5).is_none());
        let duration = guard.observe_risk("rate_limit", 6).expect("三次连续后暂停");
        assert_eq!(duration, BASE_PAUSE_MS);
        let until = guard.paused_until_ms;
        guard.observe_success(until - 1);
        assert!(guard.snapshot(until - 1).paused, "暂停期间的成功不清除暂停");
        guard.observe_success(until + 1);
        assert!(!guard.snapshot(until + 1).paused);
        for _ in 0..RISK_THRESHOLD - 1 {
            assert!(guard.observe_risk("waf_block", until + 10).is_none());
        }
        let next = guard.observe_risk("waf_block", until + 11).expect("再触发");
        assert_eq!(next, BASE_PAUSE_MS, "成功恢复后退避级别应清零");
    }

    #[test]
    fn reset_for_account_keeps_same_account_pause_and_clears_on_switch() {
        let mut guard = RiskGuard::default();
        guard.reset_for_account("uid-1");
        for _ in 0..RISK_THRESHOLD {
            let _ = guard.observe_risk("rate_limit", 10);
        }
        assert!(guard.snapshot(20).paused);
        guard.reset_for_account("uid-1");
        assert!(guard.snapshot(20).paused, "同一账号刷新 token 不应清熔断");
        guard.reset_for_account("uid-2");
        assert!(!guard.snapshot(20).paused, "切换账号后应清空");
        assert_eq!(guard.snapshot(20).consecutive_risk_signals, 0);
    }

    #[test]
    fn pause_message_mentions_reason_and_remaining_minutes() {
        let snapshot = PauseSnapshot {
            paused: true,
            paused_until_ms: Some(600_000 + 61_000),
            pause_reason: Some("channel_check".into()),
            consecutive_risk_signals: 0,
            pause_count: 1,
        };
        let message = pause_message_for(&snapshot, 600_000).expect("暂停中应有文案");
        assert!(message.contains("channel_check"), "{message}");
        assert!(message.contains("渠道校验拦截"), "{message}");
        assert!(message.contains("约 2 分钟"), "{message}");
        let resumed = PauseSnapshot {
            paused: false,
            paused_until_ms: None,
            pause_reason: None,
            consecutive_risk_signals: 0,
            pause_count: 1,
        };
        assert!(pause_message_for(&resumed, 600_000).is_none());
    }

    #[test]
    fn risk_failure_kinds_map_to_signals_and_hints() {
        for kind in ["channel_check", "account_banned", "waf_block", "rate_limit"] {
            assert_eq!(risk_signal_for_failure_kind(kind), Some(kind));
            let hint = failure_hint(kind).expect("风控类失败应给出提示");
            assert!(hint.contains("2API 风控提示"), "{hint}");
            assert!(hint.contains(kind), "{hint}");
        }
        for kind in [
            "bad_params",
            "content_blocked",
            "model_missing",
            "server",
            "none",
        ] {
            assert_eq!(risk_signal_for_failure_kind(kind), None);
            assert!(failure_hint(kind).is_none());
        }
    }

    #[test]
    fn fresh_session_state_seeds_account_without_carrying_pause() {
        let mut guard = RiskGuard::default();
        for _ in 0..RISK_THRESHOLD {
            let _ = guard.observe_risk("waf_block", 10);
        }
        assert!(guard.snapshot(10).paused);
        // restart 等价于新建状态并把当前账号记为归属
        guard = RiskGuard::default();
        guard.last_account = "uid-1".to_string();
        assert!(!guard.snapshot(10).paused);
        guard.reset_for_account("uid-1");
        assert_eq!(guard.last_account, "uid-1");
    }
}
