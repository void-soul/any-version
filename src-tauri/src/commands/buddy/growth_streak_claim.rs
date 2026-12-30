//! 连续登录（streak）档位奖励领取。
//!
//! 抽成独立文件的原因：`growth.rs` 已 871 行且在 `scripts/large-file-baseline.json`
//! 的存量白名单里（只许收缩），新增领取链路不能继续堆在它里面（AUDIT-049）。
//!
//! 背景（2026-12-05 审查发现）：我们的 streak **判定已对齐**（`parse_streak` 读 days /
//! `tier_{k}_status` / tiers），但**领取链路整段缺失** —— 前端把 `available` 渲染成
//! 「可领取」却没有任何按钮（UI 死胡同），档位奖励字段 `credit`/`energy`/`cards`/`chances`
//! 也没解析。参考侧 `growth-active.js::claimGrowthStreakReward` 走
//! `POST {apiHost}/activity/growth/redeem`，body `{tier, client_token}`，
//! 409 = 该档位已兑换（**成功终态**，不是失败），401/403 = 登录态过期。

use serde::Serialize;
use serde_json::Value;

use crate::commands::buddy::models::{BuddyAccount, BuddyPlatform};

/// 领取结果。`already_claimed` = 官方回 409，按成功终态处理。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreakClaimResult {
    pub tier: String,
    pub success: bool,
    /// 官方回 409：该档位此前已兑换（参考侧明确当作成功终态）。
    pub already_claimed: bool,
    pub message: String,
}

/// 档位奖励内容（参考 `STREAK_TIER_DEFAULTS` 的 credit/energy/cards/chances）。
/// 我们此前只解析 key/days/status，奖励内容缺失导致 UI 无法展示「领什么」。
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreakTierReward {
    pub credit: Option<i64>,
    pub energy: Option<i64>,
    pub cards: Option<i64>,
    pub chances: Option<i64>,
}

/// 从 tier 条目里解析奖励内容（字段缺失就是 None，不猜默认值）。
pub(crate) fn parse_tier_reward(tier: &Value) -> StreakTierReward {
    let field = |name: &str| tier.get(name).and_then(Value::as_i64).filter(|v| *v >= 0);
    StreakTierReward {
        credit: field("credit"),
        energy: field("energy"),
        cards: field("cards"),
        chances: field("chances"),
    }
}

/// 领取一个连续登录档位奖励（命令层入口）。
#[tauri::command]
pub async fn buddy_growth_streak_claim(
    platform: String,
    account_id: String,
    tier: String,
) -> Result<StreakClaimResult, String> {
    let platform = crate::commands::buddy::platform_from_str(&platform)?;
    let account = crate::commands::buddy::store::load_account(platform, &account_id)
        .ok_or_else(|| format!("账号不存在: {}", account_id))?;
    let account =
        crate::commands::buddy::client_sync::sync_account_tokens_and_persist(platform, &account);
    claim_streak_tier(&account, &tier).await
}

/// 领取一个连续登录档位奖励。
///
/// 语义（对齐 `growth-active.js::claimGrowthStreakReward`）：
/// - 成功 → `success=true`；
/// - HTTP 409 → `already_claimed=true` 且 `success=true`（**409 是成功终态**，
///   参考侧 `daemon.js` 会在 409 时回查 streak，tier 确为 claimed 就报 alreadyClaimed）；
/// - 401/403 → 明确报「登录态已过期」，不当作普通失败；
/// - 其它 → 失败并带上游文案。
pub async fn claim_streak_tier(
    account: &BuddyAccount,
    tier: &str,
) -> Result<StreakClaimResult, String> {
    if account.platform != BuddyPlatform::Workbuddy.as_str() {
        return Err("连续登录奖励仅支持 WorkBuddy 账号".to_string());
    }
    let tier = tier.trim();
    if tier.is_empty() {
        return Err("档位不能为空".to_string());
    }

    let body = super::api::travel_request_raw(
        reqwest::Method::POST,
        "/activity/growth/redeem",
        Some(serde_json::json!({
            "tier": tier,
            "client_token": account.access_token,
        })),
        &account.access_token,
        account.uid.as_deref(),
        account.enterprise_id.as_deref(),
        account.domain.as_deref(),
    )
    .await?;

    let status = body.status;
    let text = body.text;

    // 409 = 该档位已兑换：成功终态，不是失败。
    if status == 409 {
        return Ok(StreakClaimResult {
            tier: tier.to_string(),
            success: true,
            already_claimed: true,
            message: "该档位奖励此前已领取".to_string(),
        });
    }
    if status == 401 || status == 403 {
        return Err(format!(
            "登录态已过期，请重新登录后再领取（http={}）",
            status
        ));
    }
    if !(200..300).contains(&status) {
        return Err(format!("领取连续登录奖励失败（http={}）: {}", status, text));
    }

    let parsed: Value = serde_json::from_str(&text)
        .map_err(|_| format!("领取响应不是有效 JSON（http={}）", status))?;
    let code = parsed.get("code").and_then(Value::as_i64);
    if !matches!(code, Some(0) | None) {
        let message = parsed
            .get("message")
            .or_else(|| parsed.get("msg"))
            .and_then(Value::as_str)
            .unwrap_or("未知错误");
        return Err(format!(
            "领取连续登录奖励失败（code={}）: {}",
            code.unwrap_or(-1),
            message
        ));
    }

    Ok(StreakClaimResult {
        tier: tier.to_string(),
        success: true,
        already_claimed: false,
        message: "奖励领取成功".to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_tier_reward_fields() {
        let tier =
            json!({ "tier": "7d", "days": 7, "credit": 50, "energy": 2, "cards": 1, "chances": 1 });
        let reward = parse_tier_reward(&tier);
        assert_eq!(reward.credit, Some(50));
        assert_eq!(reward.energy, Some(2));
        assert_eq!(reward.cards, Some(1));
        assert_eq!(reward.chances, Some(1));
    }

    #[test]
    fn missing_or_negative_reward_fields_are_none() {
        // 字段缺失 → None（不猜默认值，避免 UI 显示不存在的奖励）
        let tier = json!({ "tier": "14d", "days": 14 });
        let reward = parse_tier_reward(&tier);
        assert_eq!(reward.credit, None);
        assert_eq!(reward.energy, None);
        // 负数视为无效
        let bad = json!({ "credit": -5, "energy": 3 });
        let reward = parse_tier_reward(&bad);
        assert_eq!(reward.credit, None);
        assert_eq!(reward.energy, Some(3));
    }
}
