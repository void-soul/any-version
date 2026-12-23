//! 签到路径回退（多候选端点）。
//!
//! 抽成独立文件的原因：`api/checkin.rs` 在 `scripts/large-file-baseline.json` 的存量白名单里
//! （只许收缩），2026-12-05 新增的「多路径回退」不能继续堆在它里面（AUDIT-049）。

use super::checkin::{checkin_transport_error, decode_checkin_response, CheckinResponse};
use super::request_headers::{
    attach_client_headers, attach_enterprise_headers, attach_user_and_domain, checkin_user_agent,
};
use super::{build_client, BuddyPlatform, CODEBUDDY_CN_API_ENDPOINT};
use serde_json::json;

/// 签到路径候选（对齐 WorkDaddy `checkin-result.js::CHECKIN_PATHS`）。
///
/// 官方同时存在 `/v2/billing/meter/daily-checkin` 与旧版 `/billing/meter/daily-checkin`；
/// 我们原先只打前者，上游一旦把新路径下线（或按域只保留旧路径）就整轮失败。
const CHECKIN_PATHS: [&str; 2] = [
    "/v2/billing/meter/daily-checkin",
    "/billing/meter/daily-checkin",
];

/// 命中该 HTTP 状态时继续尝试下一个候选路径。
///
/// 参考侧 `daemon.js::dailyCheckin` 的语义：401 换端点（不同域可能签发域不同），
/// 404 才继续（路径不存在），其余 4xx 与「非 404 的 2xx」直接返回结果。
/// 我们保守一点：401/403/404 都继续，最后一个路径的失败原样返回。
fn should_try_next_checkin_path(status: u16) -> bool {
    matches!(status, 401 | 403 | 404)
}

pub async fn perform_checkin(
    access_token: &str,
    uid: Option<&str>,
    enterprise_id: Option<&str>,
    domain: Option<&str>,
) -> Result<CheckinResponse, String> {
    let client = build_client()?;
    let mut first_error: Option<String> = None;

    for (index, path) in CHECKIN_PATHS.iter().enumerate() {
        let is_last = index + 1 == CHECKIN_PATHS.len();
        let url = format!("{}{}", CODEBUDDY_CN_API_ENDPOINT, path);

        // 5.13.2 实测签到头族：Electron UA + X-Client-* + X-Request-ID + X-User-Id，
        // 不发 X-Machine-ID / X-Session-ID，企业头仅在非空时发送。
        let req = client
            .post(&url)
            .header("User-Agent", checkin_user_agent())
            .header("Authorization", format!("Bearer {}", access_token))
            .header("Accept", "application/json")
            .header("Content-Type", "application/json")
            .json(&json!({}));
        let req = attach_client_headers(req, BuddyPlatform::Workbuddy);
        let req = attach_user_and_domain(req, uid, domain, BuddyPlatform::Workbuddy);
        let req = attach_enterprise_headers(req, enterprise_id);

        let resp = match req.send().await {
            Ok(resp) => resp,
            Err(e) => {
                let error = checkin_transport_error(path, &e.to_string());
                // 传输层错误不换路径：换一条路径也大概率同样连不上。
                return Err(match first_error {
                    Some(previous) => format!("{}（另一签到路径: {}）", error, previous),
                    None => error,
                });
            }
        };

        let status = resp.status().as_u16();
        let text = match resp.text().await {
            Ok(text) => text,
            Err(e) => {
                let error =
                    checkin_transport_error(&format!("{} (http={})", path, status), &e.to_string());
                return Err(match first_error {
                    Some(previous) => format!("{}（另一签到路径: {}）", error, previous),
                    None => error,
                });
            }
        };

        match decode_checkin_response(status, &text) {
            Ok(response) => return Ok(response),
            Err(error) => {
                // 最后一个路径：失败就是失败，原样返回（保留既有分类与重试语义）。
                if is_last || !should_try_next_checkin_path(status) {
                    return Err(match first_error {
                        Some(previous) if previous != error => {
                            format!("{}（另一签到路径: {}）", error, previous)
                        }
                        _ => error,
                    });
                }
                eprintln!(
                    "[Buddy] 签到路径 {} 返回 http={}，尝试下一条候选路径",
                    path, status
                );
                first_error = Some(error);
            }
        }
    }

    Err(first_error.unwrap_or_else(|| "签到失败：没有可用的签到路径".to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_auth_and_missing_paths_fall_through() {
        // 401/403（令牌域与该 host 不匹配）与 404（路径不存在）才换下一条候选
        assert!(should_try_next_checkin_path(401));
        assert!(should_try_next_checkin_path(403));
        assert!(should_try_next_checkin_path(404));
        // 400/429/5xx 换路径没有意义：原样返回，保留既有重试语义
        assert!(!should_try_next_checkin_path(400));
        assert!(!should_try_next_checkin_path(429));
        assert!(!should_try_next_checkin_path(500));
        assert!(!should_try_next_checkin_path(200));
    }

    #[test]
    fn candidate_paths_are_distinct_and_non_empty() {
        let mut seen = std::collections::HashSet::new();
        for path in CHECKIN_PATHS {
            assert!(path.starts_with('/'), "路径必须以 / 开头: {}", path);
            assert!(seen.insert(path), "候选路径重复: {}", path);
        }
    }
}
