//! Buddy 面板直连官方 API 的请求头拼装辅助（区分 WorkBuddy 与 Code CN 平台身份族）。
//!
//! 对齐依据：2026-12-23 官方 WorkBuddy 5.13.2 桌面端抓包：
//! - 签到（`daily-checkin` / `checkin-activity-status`）：Electron UA + `X-Client-*` + `X-Request-ID`，
//!   无 `X-IDE-Version`、无 `X-Machine-ID` / `X-Session-ID`；
//! - 配额 / 账号查询：`axios/1.16.1` + `Accept-Language: zh` + `X-Client-*` + `X-Request-ID`；
//! - 个人账号不发空的 `X-Enterprise-Id` / `X-Tenant-Id`（统一只在非空时注入）。

use super::super::twoapi::outbound_ua;
use super::{client_auth_host, random_hex, BuddyPlatform};

/// 签到 / 签到状态 UA（5.13.2 Electron UA）。
pub(super) fn checkin_user_agent() -> String {
    outbound_ua::checkin_ua()
}

/// 配额 / 计费查询 UA（5.13.2 `axios/1.16.1`）。
pub(super) fn billing_query_user_agent() -> String {
    outbound_ua::BILLING_QUERY_UA.to_string()
}

/// OAuth / refresh 辅助端点 UA：WorkBuddy 按 realm 单段品牌 UA，Code CN 用插件 `CodeBuddyIDE` UA。
pub(super) fn platform_chat_user_agent(platform: BuddyPlatform, domain: Option<&str>) -> String {
    match platform {
        BuddyPlatform::Workbuddy => {
            super::chat_user_agent(domain.unwrap_or(client_auth_host(platform)))
        }
        BuddyPlatform::CodebuddyCn => outbound_ua::code_cn_ua(),
    }
}

/// 平台对应的 `X-IDE-Version` 值：WorkBuddy 5.13.2 vs Code CN 插件 5.1.0。
pub(super) fn platform_ide_version(platform: BuddyPlatform) -> String {
    match platform {
        BuddyPlatform::Workbuddy => outbound_ua::client_version(),
        BuddyPlatform::CodebuddyCn => outbound_ua::code_cn_version(),
    }
}

/// 附加 `X-Client-Version` / `X-Client-Platform` / `X-Client-Product` / `X-Request-ID`（仅 WorkBuddy 族）。
pub(super) fn attach_client_headers(
    req: reqwest::RequestBuilder,
    platform: BuddyPlatform,
) -> reqwest::RequestBuilder {
    match platform {
        BuddyPlatform::Workbuddy => req
            .header("X-Client-Version", outbound_ua::client_version())
            .header("X-Client-Platform", "windows")
            .header("X-Client-Product", "WorkBuddy")
            .header("X-Request-ID", random_hex(16)),
        BuddyPlatform::CodebuddyCn => req,
    }
}

/// 附加 `X-User-Id`（非空）与 `X-Domain`（未传时回落平台认证 host），不注入设备指纹头。
pub(super) fn attach_user_and_domain(
    req: reqwest::RequestBuilder,
    uid: Option<&str>,
    domain: Option<&str>,
    platform: BuddyPlatform,
) -> reqwest::RequestBuilder {
    let mut req = req;
    if let Some(u) = uid.map(str::trim).filter(|u| !u.is_empty()) {
        req = req.header("X-User-Id", u);
    }
    let d = domain
        .map(str::trim)
        .filter(|d| !d.is_empty())
        .unwrap_or_else(|| client_auth_host(platform));
    req.header("X-Domain", d)
}

/// 仅在 `enterprise_id` 非空白时附加 `X-Enterprise-Id` 与 `X-Tenant-Id`。
pub(super) fn attach_enterprise_headers(
    req: reqwest::RequestBuilder,
    enterprise_id: Option<&str>,
) -> reqwest::RequestBuilder {
    match enterprise_id.map(str::trim).filter(|v| !v.is_empty()) {
        Some(eid) => req
            .header("X-Enterprise-Id", eid)
            .header("X-Tenant-Id", eid),
        None => req,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header_values(builder: reqwest::RequestBuilder) -> Vec<(String, String)> {
        let req = builder.build().expect("构建请求");
        req.headers()
            .iter()
            .map(|(k, v)| {
                (
                    k.as_str().to_ascii_lowercase(),
                    v.to_str().unwrap_or("").to_string(),
                )
            })
            .collect()
    }

    fn get<'a>(pairs: &'a [(String, String)], name: &str) -> Option<&'a str> {
        pairs
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    #[test]
    fn workbuddy_client_headers_carry_version_platform_product_and_request_id() {
        let req = attach_client_headers(
            reqwest::Client::new().post("https://example.test"),
            BuddyPlatform::Workbuddy,
        );
        let pairs = header_values(req);
        assert_eq!(
            get(&pairs, "x-client-version"),
            Some(outbound_ua::client_version().as_str())
        );
        assert_eq!(get(&pairs, "x-client-platform"), Some("windows"));
        assert_eq!(get(&pairs, "x-client-product"), Some("WorkBuddy"));
        let rid = get(&pairs, "x-request-id").expect("带 X-Request-ID");
        assert_eq!(rid.len(), 32);
        assert!(rid.bytes().all(|b| b.is_ascii_hexdigit()));
    }

    #[test]
    fn enterprise_headers_only_attached_when_non_blank() {
        let client = reqwest::Client::new();
        for blank in [None, Some(""), Some("   ")] {
            let pairs = header_values(attach_enterprise_headers(
                client.get("https://example.test"),
                blank,
            ));
            assert!(get(&pairs, "x-enterprise-id").is_none());
            assert!(get(&pairs, "x-tenant-id").is_none());
        }
        let pairs = header_values(attach_enterprise_headers(
            client.get("https://example.test"),
            Some(" ent-9 "),
        ));
        assert_eq!(get(&pairs, "x-enterprise-id"), Some("ent-9"));
        assert_eq!(get(&pairs, "x-tenant-id"), Some("ent-9"));
    }

    #[test]
    fn domain_falls_back_per_platform() {
        let client = reqwest::Client::new();
        let pairs = header_values(attach_user_and_domain(
            client.get("https://example.test"),
            Some(" u1 "),
            None,
            BuddyPlatform::Workbuddy,
        ));
        assert_eq!(get(&pairs, "x-user-id"), Some("u1"));
        assert_eq!(get(&pairs, "x-domain"), Some("www.workbuddy.cn"));

        let pairs = header_values(attach_user_and_domain(
            client.get("https://example.test"),
            None,
            Some("  "),
            BuddyPlatform::CodebuddyCn,
        ));
        assert_eq!(get(&pairs, "x-user-id"), None);
        assert_eq!(get(&pairs, "x-domain"), Some("www.codebuddy.cn"));
    }

    #[test]
    fn platform_user_agents_and_ide_versions_differ() {
        assert!(platform_chat_user_agent(BuddyPlatform::Workbuddy, None)
            .starts_with("WorkBuddy/5.13.2"));
        assert!(platform_chat_user_agent(BuddyPlatform::CodebuddyCn, None)
            .starts_with("CodeBuddyIDE/5.1.0"));
        assert_eq!(platform_ide_version(BuddyPlatform::Workbuddy), "5.13.2");
        assert_eq!(platform_ide_version(BuddyPlatform::CodebuddyCn), "5.1.0");
        assert!(checkin_user_agent().contains("WorkBuddy/5.13.2 "));
        assert_eq!(billing_query_user_agent(), "axios/1.16.1");
    }
}
