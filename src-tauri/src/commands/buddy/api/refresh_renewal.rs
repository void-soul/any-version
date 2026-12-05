//! 续期域：到期归一 / 死号跳过 / 刷新失败可见性。
//!
//! 抽成独立文件的原因：`api/refresh.rs` 在 `scripts/large-file-baseline.json` 的存量白名单里
//! （只许收缩），新增语义不能继续堆在它里面（AUDIT-049）。
//!
//! 2026-12-05 审查发现并修掉的四件事：
//! 1. **非吊销刷新失败被丢弃**：配额查询成功时 `refresh_warning` 只进 `eprintln!`，
//!    界面与诊断都看不到（2026-10-17~10-23 就是这么瞎了 6 天）。现在落进 `auth_raw`。
//! 2. **死号仍发 3 个积分请求**：令牌已判吊销、或已知过期且本轮刷新失败时，
//!    dosage / payment / userResource 三个请求必然 401，白打一轮。
//! 3. **吊销判定一边漏认一边误杀**：主路径只认文案不认数字码 `12153`，
//!    而 `quota.rs` 把任意 401/403 直接判吊销（单次网关抖动就杀号）。
//! 4. **未知到期每次调用都刷**：`expiresAt=0`/缺失时 `refresh_due_at` 无条件返回 true。

use serde_json::{json, Value};

use super::quota::{fetch_dosage_notify, fetch_payment_type};
use super::travel::{auth_expired_error, revoked_error};
use crate::commands::buddy::models::BuddyPlatform;

/// 已知且有效的到期时刻（毫秒）。0 / 负数 / 缺失一律按**未知**处理。
///
/// 对齐 WorkDaddy `scripts/token-refresh.js::normalizeTimestamp`：
/// `!Number.isFinite(number) || number <= 0 → null`，即「缺失 = 0 = 未知，不当已过期」。
pub(super) fn known_expiry_ms(expires_at: Option<i64>) -> Option<i64> {
    expires_at.filter(|ms| *ms > 0)
}

/// 令牌是否**已知**过期（未知到期不算过期）。
pub(super) fn token_known_expired(expires_at: Option<i64>, now_ms: i64) -> bool {
    known_expiry_ms(expires_at).is_some_and(|ms| ms <= now_ms)
}

/// 本轮是否跳过 dosage / payment / userResource 三个积分请求。
///
/// - 刷新已被判吊销 → 跳过：refresh 都救不回来，再发只是必 401。
/// - 令牌已知过期且本轮没刷成功 → 跳过：死令牌发出去必然 401。
///
/// 其余情况照发：未过期的令牌即使刷新失败也可能仍能查到配额。
pub(super) fn should_skip_quota_requests(revoked: bool, known_expired: bool, refreshed: bool) -> bool {
    revoked || (known_expired && !refreshed)
}

/// 跳过积分请求时写进 `quota_query_last_error` 的原因（不带 AUTH_ 前缀：
/// 吊销结论已经在 `status` 上，这里只解释「为什么没查」）。
pub(super) fn quota_skip_reason(revoked: Option<&str>, known_expired: bool) -> String {
    if let Some(detail) = revoked {
        return format!(
            "登录态已被吊销，已跳过用量查询（{}）",
            detail.trim()
        );
    }
    if known_expired {
        return "访问令牌已过期且本轮刷新失败，已跳过用量查询".to_string();
    }
    "已跳过用量查询".to_string()
}

/// 配额接口鉴权失败的分类（401/403）。
///
/// 2026-12-05 修正：原先任意 401/403 一律判「吊销」，一次网关抖动 / 限流就把好号打成
/// `auth_revoked`（自动签到与旅行随即停跑）。现在只有**明确**的会话失效信号
/// （业务码 `12153` 或 refresh 侧那套吊销文案）才判吊销，其余按「这次没通过鉴权，
/// 刷新一次可能还有救」交给上层强制刷新一次。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum QuotaAuthFailure {
    /// 会话已失效，刷新救不回来
    Revoked(String),
    /// 本次鉴权没过，刷新一次可能恢复
    Expired(String),
}

impl QuotaAuthFailure {
    pub(super) fn into_error(self) -> String {
        match self {
            QuotaAuthFailure::Revoked(detail) => revoked_error(&detail),
            QuotaAuthFailure::Expired(detail) => auth_expired_error(&detail),
        }
    }
}

/// 纯判定（便于单测）：HTTP 状态 + 业务码 + 文案。
pub(super) fn classify_quota_auth_failure(
    status: u16,
    code: Option<i64>,
    message: &str,
) -> QuotaAuthFailure {
    let detail = if message.trim().is_empty() {
        format!("HTTP {}", status)
    } else {
        format!("HTTP {}: {}", status, message.trim())
    };
    if super::travel::is_session_dead_code(code) || super::travel::is_revoked_refresh_error(message)
    {
        return QuotaAuthFailure::Revoked(detail);
    }
    QuotaAuthFailure::Expired(detail)
}

/// 刷新诊断落盘：成功记 `lastRefreshTime` 并清掉旧错误，失败记 `lastRefreshError(+At)`。
///
/// 关键点：**非吊销的刷新失败也要留痕**。原先它只在配额也失败时被拼进错误文案，
/// 配额成功就彻底消失 —— 而「刷新长期失败、靠未过期 access token 撑」正是 2026-10-23
/// 整片 401 的前兆。
pub(super) fn apply_refresh_diagnostics(
    auth_raw: Option<Value>,
    refreshed_at: Option<i64>,
    warning: Option<&str>,
    now_ms: i64,
) -> Option<Value> {
    let mut raw = auth_raw.unwrap_or_else(|| json!({}));
    let Some(obj) = raw.as_object_mut() else {
        return Some(raw);
    };
    match refreshed_at {
        Some(ms) => {
            obj.insert("lastRefreshTime".to_string(), json!(ms));
            obj.remove("lastRefreshError");
            obj.remove("lastRefreshErrorAt");
        }
        None => {
            if let Some(message) = warning.map(str::trim).filter(|s| !s.is_empty()) {
                obj.insert("lastRefreshError".to_string(), json!(message));
                obj.insert("lastRefreshErrorAt".to_string(), json!(now_ms));
            }
        }
    }
    Some(raw)
}

/// 已判吊销且仍在冷却期内 → 批量路径跳过。
///
/// 面板每次打开都会自动同步一次，不设冷却等于每次打开都把死号打成一轮 401 风暴
/// （2026-10-23 的教训之一）。`buddy_query_all_usage` 已有这段逻辑，
/// `buddy_refresh_tokens`（刷新选中/全部）此前没有 —— 一并收口到同一个纯函数。
pub fn revoked_cooldown_active(
    status: Option<&str>,
    last_error_at: Option<i64>,
    now_ms: i64,
    cooldown_ms: i64,
) -> bool {
    status == Some(super::travel::STATUS_AUTH_REVOKED)
        && last_error_at.is_some_and(|at| now_ms.saturating_sub(at) < cooldown_ms)
}

/// dosage + payment 两个旁路请求（与 userResource 同批，失败不阻断）。
///
/// 抽出来是为了让 `refresh.rs` 少两段 9 行调用（该文件只许收缩）。
pub(super) async fn fetch_quota_side_channels(
    platform: BuddyPlatform,
    access: &str,
    uid: Option<&str>,
    enterprise_id: Option<&str>,
    domain: Option<&str>,
) -> (Option<Value>, Option<Value>) {
    let dosage = fetch_dosage_notify(platform, access, uid, enterprise_id, domain)
        .await
        .ok();
    let payment = fetch_payment_type(platform, access, uid, enterprise_id, domain)
        .await
        .ok();
    (dosage, payment)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn non_positive_expiry_is_unknown_not_expired() {
        assert_eq!(known_expiry_ms(Some(0)), None);
        assert_eq!(known_expiry_ms(Some(-1)), None);
        assert_eq!(known_expiry_ms(None), None);
        assert_eq!(known_expiry_ms(Some(1_792_728_000_000)), Some(1_792_728_000_000));
        // 未知到期 ≠ 已过期（否则每个老账号每轮都被当成死号）
        assert!(!token_known_expired(None, 1_792_728_000_000));
        assert!(!token_known_expired(Some(0), 1_792_728_000_000));
        assert!(token_known_expired(Some(1_000), 2_000));
        assert!(!token_known_expired(Some(3_000), 2_000));
    }

    #[test]
    fn dead_accounts_skip_the_three_quota_requests() {
        // 已判吊销 → 跳过
        assert!(should_skip_quota_requests(true, false, false));
        assert!(should_skip_quota_requests(true, true, true));
        // 已知过期且本轮没刷成功 → 跳过
        assert!(should_skip_quota_requests(false, true, false));
        // 已知过期但本轮刷成功了 → 照发（用的是新令牌）
        assert!(!should_skip_quota_requests(false, true, true));
        // 未过期、刷新失败 → 照发（现有令牌可能仍有效）
        assert!(!should_skip_quota_requests(false, false, false));
    }

    #[test]
    fn skip_reason_explains_why_nothing_was_queried() {
        let revoked = quota_skip_reason(Some("invalid_grant"), false);
        assert!(revoked.contains("吊销"));
        assert!(revoked.contains("invalid_grant"));
        let expired = quota_skip_reason(None, true);
        assert!(expired.contains("已过期"));
        // 不带 AUTH_ 前缀：不能被上层当成"再刷一次还能救"
        assert!(!revoked.starts_with(super::super::travel::AUTH_EXPIRED_PREFIX));
        assert!(!expired.starts_with(super::super::travel::AUTH_REVOKED_PREFIX));
    }

    #[test]
    fn plain_401_is_not_treated_as_revoked() {
        // 网关拦截页 / 限流：只说"这次没过鉴权"，交给上层强制刷新一次
        match classify_quota_auth_failure(401, None, "") {
            QuotaAuthFailure::Expired(detail) => assert_eq!(detail, "HTTP 401"),
            other => panic!("纯 401 不该判吊销: {:?}", other),
        }
        assert_eq!(
            classify_quota_auth_failure(403, Some(10001), "rate limited"),
            QuotaAuthFailure::Expired("HTTP 403: rate limited".to_string())
        );
        // 明确的会话失效信号才判吊销
        assert!(matches!(
            classify_quota_auth_failure(401, Some(12153), "session dead"),
            QuotaAuthFailure::Revoked(_)
        ));
        assert!(matches!(
            classify_quota_auth_failure(401, None, "invalid_grant"),
            QuotaAuthFailure::Revoked(_)
        ));
        // 分类结果带上前缀，上层据此分流
        assert!(QuotaAuthFailure::Revoked("x".into())
            .into_error()
            .starts_with(super::super::travel::AUTH_REVOKED_PREFIX));
        assert!(QuotaAuthFailure::Expired("x".into())
            .into_error()
            .starts_with(super::super::travel::AUTH_EXPIRED_PREFIX));
    }

    #[test]
    fn refresh_warning_survives_a_successful_quota_query() {
        // 刷新失败 → 落进 auth_raw（配额成功也留痕）
        let raw = apply_refresh_diagnostics(None, None, Some("连接超时"), 1_000);
        let obj = raw.unwrap();
        assert_eq!(obj["lastRefreshError"], json!("连接超时"));
        assert_eq!(obj["lastRefreshErrorAt"], json!(1_000));
        assert!(obj.get("lastRefreshTime").is_none());

        // 刷新成功 → 记时间并清掉旧错误
        let raw = apply_refresh_diagnostics(Some(obj.clone()), Some(2_000), None, 3_000);
        let obj = raw.unwrap();
        assert_eq!(obj["lastRefreshTime"], json!(2_000));
        assert!(obj.get("lastRefreshError").is_none());
        assert!(obj.get("lastRefreshErrorAt").is_none());

        // 空文案不写垃圾字段
        let raw = apply_refresh_diagnostics(None, None, Some("   "), 1_000).unwrap();
        assert!(raw.get("lastRefreshError").is_none());
    }

    #[test]
    fn revoked_cooldown_only_skips_inside_the_window() {
        let now = 1_792_728_000_000i64;
        let hour = 3_600_000;
        assert!(revoked_cooldown_active(Some("auth_revoked"), Some(now - hour / 2), now, hour));
        assert!(!revoked_cooldown_active(Some("auth_revoked"), Some(now - 2 * hour), now, hour));
        // 恰好到边界（差值 == 冷却期）已出冷却期
        assert!(!revoked_cooldown_active(Some("auth_revoked"), Some(now - hour), now, hour));
        // 非吊销账号不跳过；没有错误时间戳的吊销号也不跳过（让它去试一次）
        assert!(!revoked_cooldown_active(Some("normal"), Some(now), now, hour));
        assert!(!revoked_cooldown_active(Some("auth_revoked"), None, now, hour));
    }
}
