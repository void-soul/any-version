//! 签到状态接口的路径回退与「空活动载荷」判定。
//!
//! 抽成独立文件的原因：`api/checkin.rs` 在 `scripts/large-file-baseline.json` 的存量白名单里
//! （只许收缩，AUDIT-049），状态接口的回退逻辑不能继续堆在它里面。
//!
//! 真机实测（2026-12-14，个人账号，两个官方域结果一致）：
//! - 主路径 `/v2/billing/meter/checkin-activity-status` 返回真实活动数据；
//! - 回退路径 `/v2/billing/meter/checkin-status`（以及客户端的非 v2 变体
//!   `/billing/meter/checkin-status`）都返回 **HTTP 200 + code=0 + 全零空载荷**
//!   （`active:false / today_checked_in:false / streak_days:0 / daily_credit:0`）。
//!
//! 主路径瞬时故障（5xx / 超时 / 传输层错误）时若把空载荷当成真实状态，自动签到会走
//! `Ok(status) if !status.active` 分支：记一条「活动未开启」、把当日归档写成 INACTIVE 并跳过签到。
//! 所以回退命中空载荷时必须按失败处理，把主路径的真实错误带回给调用方。

use super::checkin::{
    checkin_transport_error, combine_checkin_status_errors, decode_checkin_status_response,
    CheckinStatusResponse,
};
use super::{billing_user_agent, build_client, CODEBUDDY_CN_API_ENDPOINT};
use serde_json::json;

/// 签到状态路径候选（顺序即优先级）：主路径 → 回退路径。
const CHECKIN_STATUS_PATHS: [&str; 2] = [
    "/v2/billing/meter/checkin-activity-status",
    "/v2/billing/meter/checkin-status",
];

/// 是否为回退路径返回的「空活动载荷」。
///
/// **只用于回退路径的响应**：主路径的响应一律原样返回 —— 上游真的结束活动时也可能给全零，
/// 我们不能替它下结论。判定条件取「活动未开启 + 今日未签 + 连签与积分为 0」，
/// 这样「活动真结束但有历史连签」的载荷不会被误判成空载荷。
pub fn is_degenerate_status(status: &CheckinStatusResponse) -> bool {
    !status.active
        && !status.today_checked_in
        && status.streak_days == 0
        && status.daily_credit == 0
}

/// 回退命中空载荷时的错误文案。
///
/// 刻意不带 `(http=` / 传输层前缀 / AUTH 前缀：`is_retryable_checkin_error` 认不出它，
/// `combine_checkin_status_errors` 就会优先保留主路径那个**可重试**的真实错误。
fn degenerate_error(path: &str) -> String {
    format!(
        "签到状态回退接口 {} 返回空活动载荷（active=false 且连签/积分为 0），不作为真实状态",
        path
    )
}

async fn fetch_status_from(
    path: &str,
    access_token: &str,
    uid: Option<&str>,
    enterprise_id: Option<&str>,
    domain: Option<&str>,
) -> Result<CheckinStatusResponse, String> {
    let client = build_client()?;
    let url = format!("{}{}", CODEBUDDY_CN_API_ENDPOINT, path);

    let mut req = client
        .post(&url)
        .header("User-Agent", billing_user_agent())
        .header("Authorization", format!("Bearer {}", access_token))
        .header("Accept", "application/json")
        .header("Content-Type", "application/json")
        .json(&json!({}));

    if let Some(u) = uid {
        req = super::super::device_headers::attach(req.header("X-User-Id", u), u);
    }
    if let Some(eid) = enterprise_id {
        req = req.header("X-Enterprise-Id", eid);
        req = req.header("X-Tenant-Id", eid);
    }
    if let Some(d) = domain {
        req = req.header("X-Domain", d);
    }

    let resp = req
        .send()
        .await
        .map_err(|error| checkin_transport_error(path, &error.to_string()))?;
    let status = resp.status().as_u16();
    let text = resp.text().await.map_err(|error| {
        checkin_transport_error(&format!("{} (http={})", path, status), &error.to_string())
    })?;
    decode_checkin_status_response(status, &text)
}

/// 查签到状态：主路径优先，失败才回退；回退返回空活动载荷时按失败处理。
pub async fn fetch_checkin_status(
    access_token: &str,
    uid: Option<&str>,
    enterprise_id: Option<&str>,
    domain: Option<&str>,
) -> Result<CheckinStatusResponse, String> {
    let mut first_error: Option<String> = None;

    for (index, path) in CHECKIN_STATUS_PATHS.iter().enumerate() {
        let is_last = index + 1 == CHECKIN_STATUS_PATHS.len();
        match fetch_status_from(path, access_token, uid, enterprise_id, domain).await {
            Ok(status) => {
                // 主路径（index == 0）原样返回；只有回退路径的响应才做空载荷判定。
                if index == 0 || !is_degenerate_status(&status) {
                    return Ok(status);
                }
                let empty = degenerate_error(path);
                return Err(match first_error {
                    Some(activity_err) => combine_checkin_status_errors(&activity_err, &empty),
                    None => empty,
                });
            }
            Err(error) => {
                if is_last {
                    return Err(match first_error {
                        Some(activity_err) => combine_checkin_status_errors(&activity_err, &error),
                        None => error,
                    });
                }
                eprintln!(
                    "[Buddy] 签到状态路径 {} 失败（{}），尝试回退路径",
                    path, error
                );
                first_error = Some(error);
            }
        }
    }

    Err(first_error.unwrap_or_else(|| "签到状态查询失败：没有可用的状态路径".to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(
        active: bool,
        today_checked_in: bool,
        streak_days: i64,
        daily_credit: i64,
    ) -> CheckinStatusResponse {
        CheckinStatusResponse {
            today_checked_in,
            active,
            streak_days,
            daily_credit,
            today_credit: None,
            next_streak_day: None,
            is_streak_day: None,
            checkin_dates: None,
            streak_bonus_days: None,
            streak_bonus_credit: None,
        }
    }

    #[test]
    fn all_zero_inactive_payload_is_degenerate() {
        assert!(is_degenerate_status(&status(false, false, 0, 0)));
    }

    #[test]
    fn real_fallback_body_decodes_to_degenerate() {
        // 真机回退路径的原始响应（2026-12-14）：HTTP 200 + code=0 + 全零空载荷
        let body = r#"{"code":0,"msg":"OK","data":{"active":false,"today_checked_in":false,"daily_credit":0,"today_credit":0,"total_credits":0,"cumulative_days":0,"streak_days":0,"checkin_dates":null,"start_time":"","end_time":"","bonus_credit":0,"tomorrow_credit":0}}"#;
        let parsed = decode_checkin_status_response(200, body).expect("回退响应应能解码");
        assert!(
            is_degenerate_status(&parsed),
            "回退路径的空载荷必须被判为无效：{:?}",
            parsed
        );
    }

    #[test]
    fn real_active_payload_is_not_degenerate() {
        // 真机主路径的原始响应（2026-12-14）
        let body = r#"{"code":0,"msg":"OK","data":{"active":true,"today_checked_in":true,"daily_credit":100,"today_credit":100,"total_credits":6900,"cumulative_days":69,"streak_days":69,"checkin_dates":[],"start_time":"2026-09-30 00:00:00","end_time":"2026-12-31 23:59:59","bonus_credit":0,"tomorrow_credit":100,"is_streak_day":false,"next_streak_day":0,"streak_bonus_days":0,"streak_bonus_credit":0}}"#;
        let parsed = decode_checkin_status_response(200, body).expect("主路径响应应能解码");
        assert!(!is_degenerate_status(&parsed));
    }

    #[test]
    fn inactive_with_history_is_not_degenerate() {
        // 活动真结束但有历史连签：不是空载荷，不能误判
        assert!(!is_degenerate_status(&status(false, false, 5, 0)));
        assert!(!is_degenerate_status(&status(false, false, 0, 100)));
    }

    #[test]
    fn checked_in_today_is_not_degenerate() {
        assert!(!is_degenerate_status(&status(false, true, 0, 0)));
    }

    #[test]
    fn degenerate_error_is_not_classified_as_retryable_or_auth() {
        let error = degenerate_error("/v2/billing/meter/checkin-status");
        assert!(!super::super::is_retryable_checkin_error(&error));
        assert!(!error.starts_with(super::super::AUTH_EXPIRED_PREFIX));
        assert!(!error.starts_with(super::super::AUTH_REVOKED_PREFIX));
    }

    #[test]
    fn candidate_paths_are_distinct_and_non_empty() {
        let mut seen = std::collections::HashSet::new();
        for path in CHECKIN_STATUS_PATHS {
            assert!(path.starts_with('/'), "路径必须以 / 开头: {}", path);
            assert!(seen.insert(path), "候选路径重复: {}", path);
        }
    }
}
