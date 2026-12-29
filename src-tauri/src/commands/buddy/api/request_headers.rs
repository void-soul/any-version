//! Buddy 面板直连官方 API 的请求头拼装辅助（区分 WorkBuddy 与 Code CN 平台身份族）。
//!
//! 对齐依据：2026-12-29 官方 WorkBuddy 5.14.2 桌面端抓包（沿用 5.13.2 基础头族并新增版本头）：
//! - 签到（`daily-checkin` / `checkin-activity-status`）：Electron UA + `X-Client-*` +
//!   `X-IDE-Version` + `X-Product-Version` + `X-Request-ID`，无 `X-Machine-ID` / `X-Session-ID`；
//! - 配额 / 计费查询：`axios/1.16.1` + `Accept-Language: zh` + `X-Client-*` + 上述两个版本头 + `X-Request-ID`；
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

/// 附加 `X-Client-*`、`X-IDE-Version`、`X-Product-Version`、`X-Request-ID`（仅 WorkBuddy 族）。
/// 5.14.2 实抓：续期、签到状态、daily-checkin、配额查询均带 `X-IDE-Version` 与 `X-Product-Version`。
pub(super) fn attach_client_headers(
    req: reqwest::RequestBuilder,
    platform: BuddyPlatform,
) -> reqwest::RequestBuilder {
    match platform {
        BuddyPlatform::Workbuddy => {
            let version = outbound_ua::client_version();
            req.header("X-Client-Version", version.clone())
                .header("X-Client-Platform", "windows")
                .header("X-Client-Product", "WorkBuddy")
                .header("X-IDE-Version", version.clone())
                .header("X-Product-Version", version)
                .header("X-Request-ID", random_hex(16))
        }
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

/// 生成 Code CN 业务请求的 `X-Request-Trace-Id`（带连字符 UUID v4，每次请求随机生成）。
fn code_cn_request_trace_id() -> String {
    let hex = random_hex(16);
    let mut chars: Vec<char> = hex.chars().collect();
    chars[12] = '4';
    let variant = u32::from_str_radix(&hex[16..17], 16).unwrap_or(0) % 4;
    chars[16] = ['8', '9', 'a', 'b'][variant as usize];
    let s: String = chars.into_iter().collect();
    format!(
        "{}-{}-{}-{}-{}",
        &s[0..8],
        &s[8..12],
        &s[12..16],
        &s[16..20],
        &s[20..32]
    )
}

/// Code CN 插件业务指纹头（5.1.1 `/v2/chat/rate-limit/progress` 抓包对齐）；WorkBuddy 原样返回。
pub(super) fn attach_code_cn_business_headers(
    req: reqwest::RequestBuilder,
    platform: BuddyPlatform,
) -> reqwest::RequestBuilder {
    match platform {
        BuddyPlatform::CodebuddyCn => {
            let version = outbound_ua::code_cn_version();
            req.header("X-IDE-Name", "CodeBuddyIDE")
                .header("X-IDE-Type", "CodeBuddyIDE")
                .header("X-IDE-Version", version.clone())
                .header("X-Product-Version", version)
                .header("X-Env-ID", "production")
                .header("X-Product", "SaaS")
                .header("X-Request-Trace-Id", code_cn_request_trace_id())
        }
        BuddyPlatform::Workbuddy => req,
    }
}

/// 账号列表 `/accounts` 请求：Code CN 走插件 UA + 业务指纹头，WorkBuddy 保持原 UA + Authorization。
pub(super) fn accounts_request(
    client: &reqwest::Client,
    url: &str,
    platform: BuddyPlatform,
    access_token: &str,
) -> reqwest::RequestBuilder {
    let req = client
        .get(url)
        .header("User-Agent", platform_chat_user_agent(platform, None))
        .header("Authorization", format!("Bearer {}", access_token));
    attach_code_cn_business_headers(req, platform)
}

fn workbuddy_refresh_host(domain: Option<&str>) -> String {
    let host = domain
        .map(str::trim)
        .unwrap_or("")
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .trim_end_matches('/')
        .trim()
        .to_string();
    if host.is_empty() {
        client_auth_host(BuddyPlatform::Workbuddy).to_string()
    } else {
        host
    }
}

/// 续期 URL：WorkBuddy 打账号认证域（默认 `www.workbuddy.cn`，2026-12-25 重启实抓 `#145`）；
/// Code CN 打插件网关 `https://copilot.tencent.com`（`product.json` `endpoint` + `prefixPath`），
/// `X-Domain` 仍由 `attach_user_and_domain` 保持 `www.codebuddy.cn`。
pub(super) fn token_refresh_url(platform: BuddyPlatform, domain: Option<&str>) -> String {
    match platform {
        BuddyPlatform::Workbuddy => format!(
            "https://{}{}/auth/token/refresh",
            workbuddy_refresh_host(domain),
            super::API_PREFIX
        ),
        BuddyPlatform::CodebuddyCn => {
            format!(
                "https://copilot.tencent.com{}/auth/token/refresh",
                super::API_PREFIX
            )
        }
    }
}

/// Token 续期请求（`X-Auth-Refresh-Source: plugin`、body `{}`，分平台对齐官方 UA 与头族）。
pub(super) fn token_refresh_request(
    client: &reqwest::Client,
    platform: BuddyPlatform,
    access_token: &str,
    refresh_token: &str,
    domain: Option<&str>,
    uid: Option<&str>,
) -> reqwest::RequestBuilder {
    let url = token_refresh_url(platform, domain);
    let req = client
        .post(&url)
        .header("Authorization", format!("Bearer {}", access_token))
        .header("X-Refresh-Token", refresh_token)
        .header("X-Auth-Refresh-Source", "plugin")
        .json(&serde_json::json!({}));
    match platform {
        BuddyPlatform::Workbuddy => {
            let host = workbuddy_refresh_host(domain);
            let req = attach_user_and_domain(req, uid, Some(&host), platform)
                .header("User-Agent", outbound_ua::cli_ua_for(&host))
                .header("Accept", "application/json, text/plain, */*")
                .header("X-Product", "SaaS");
            attach_client_headers(req, platform)
        }
        BuddyPlatform::CodebuddyCn => {
            let req = attach_user_and_domain(req, uid, domain, platform)
                .header("User-Agent", platform_chat_user_agent(platform, None));
            attach_code_cn_business_headers(req, platform)
        }
    }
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
        assert_eq!(get(&pairs, "x-ide-version"), Some("5.14.2"));
        assert_eq!(get(&pairs, "x-product-version"), Some("5.14.2"));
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
    fn platform_user_agents_differ() {
        assert!(platform_chat_user_agent(BuddyPlatform::Workbuddy, None)
            .starts_with("WorkBuddy/5.14.2"));
        assert!(platform_chat_user_agent(BuddyPlatform::CodebuddyCn, None)
            .starts_with("CodeBuddyIDE/5.1.1"));
        assert!(checkin_user_agent().contains("WorkBuddy/5.14.2 "));
        assert_eq!(billing_query_user_agent(), "axios/1.16.1");
    }

    fn assert_uuid_v4_shape(value: &str) {
        assert_eq!(value.len(), 36, "{value}");
        for i in [8, 13, 18, 23] {
            assert_eq!(value.as_bytes()[i], b'-', "{value}");
        }
        let hex: String = value.chars().filter(|c| *c != '-').collect();
        assert_eq!(hex.len(), 32, "{value}");
        assert!(hex.bytes().all(|b| b.is_ascii_hexdigit()), "{value}");
        assert_eq!(hex.as_bytes()[12], b'4', "{value}");
        assert!(
            matches!(hex.as_bytes()[16], b'8' | b'9' | b'a' | b'b'),
            "{value}"
        );
    }

    #[test]
    fn code_cn_accounts_request_matches_5_1_1_business_capture() {
        let client = reqwest::Client::new();
        let url = "https://copilot.tencent.com/v2/plugin/accounts";
        let pairs = header_values(accounts_request(
            &client,
            url,
            BuddyPlatform::CodebuddyCn,
            "tok",
        ));
        assert_eq!(
            get(&pairs, "user-agent"),
            Some(
                "CodeBuddyIDE/5.1.1 CodeBuddy/5.1.1 Agent/CBC/0.2.0-snapshot-714220af3889215050c0d2e03f6803edebd59e51"
            )
        );
        assert_eq!(get(&pairs, "authorization"), Some("Bearer tok"));
        assert_eq!(get(&pairs, "x-ide-name"), Some("CodeBuddyIDE"));
        assert_eq!(get(&pairs, "x-ide-type"), Some("CodeBuddyIDE"));
        assert_eq!(get(&pairs, "x-ide-version"), Some("5.1.1"));
        assert_eq!(get(&pairs, "x-product-version"), Some("5.1.1"));
        assert_eq!(get(&pairs, "x-env-id"), Some("production"));
        assert_eq!(get(&pairs, "x-product"), Some("SaaS"));
        assert_eq!(get(&pairs, "x-request-id"), None);
        assert_eq!(get(&pairs, "x-client-version"), None);

        let trace = get(&pairs, "x-request-trace-id").expect("带 X-Request-Trace-Id");
        assert_uuid_v4_shape(trace);
        let second = header_values(accounts_request(
            &client,
            url,
            BuddyPlatform::CodebuddyCn,
            "tok",
        ));
        assert_ne!(get(&second, "x-request-trace-id"), Some(trace));
    }

    #[test]
    fn workbuddy_accounts_request_keeps_existing_headers() {
        let client = reqwest::Client::new();
        let pairs = header_values(accounts_request(
            &client,
            "https://copilot.tencent.com/v2/plugin/accounts",
            BuddyPlatform::Workbuddy,
            "tok",
        ));
        assert!(get(&pairs, "user-agent")
            .unwrap_or("")
            .starts_with("WorkBuddy/"));
        assert_eq!(get(&pairs, "authorization"), Some("Bearer tok"));
        assert_eq!(get(&pairs, "x-ide-name"), None);
        assert_eq!(get(&pairs, "x-ide-type"), None);
        assert_eq!(get(&pairs, "x-product-version"), None);
        assert_eq!(get(&pairs, "x-env-id"), None);
        assert_eq!(get(&pairs, "x-product"), None);
        assert_eq!(get(&pairs, "x-request-trace-id"), None);
    }

    fn req_header<'a>(req: &'a reqwest::Request, name: &str) -> Option<&'a str> {
        req.headers().get(name).and_then(|v| v.to_str().ok())
    }

    fn body_str(req: &reqwest::Request) -> Option<&str> {
        req.body()
            .and_then(|b| b.as_bytes())
            .and_then(|b| std::str::from_utf8(b).ok())
    }

    #[test]
    fn workbuddy_token_refresh_request_matches_5_14_2_restart_capture() {
        let client = reqwest::Client::new();
        let builder = token_refresh_request(
            &client,
            BuddyPlatform::Workbuddy,
            "acc-tok",
            "ref-tok",
            Some("www.workbuddy.cn"),
            Some("uid-1"),
        );
        let req = builder.build().expect("构建 WorkBuddy 刷新请求");
        assert_eq!(
            req.url().as_str(),
            "https://www.workbuddy.cn/v2/plugin/auth/token/refresh"
        );
        assert_eq!(req.method(), reqwest::Method::POST);
        assert_eq!(body_str(&req), Some("{}"));
        assert_eq!(req_header(&req, "content-type"), Some("application/json"));
        assert_eq!(
            req_header(&req, "user-agent"),
            Some("WorkBuddy/5.14.2 WorkBuddy/5.14.2 CLI/2.191.1")
        );
        assert_eq!(
            req_header(&req, "accept"),
            Some("application/json, text/plain, */*")
        );
        assert_eq!(req_header(&req, "authorization"), Some("Bearer acc-tok"));
        assert_eq!(req_header(&req, "x-refresh-token"), Some("ref-tok"));
        assert_eq!(req_header(&req, "x-auth-refresh-source"), Some("plugin"));
        assert_eq!(req_header(&req, "x-client-version"), Some("5.14.2"));
        assert_eq!(req_header(&req, "x-client-platform"), Some("windows"));
        assert_eq!(req_header(&req, "x-client-product"), Some("WorkBuddy"));
        assert_eq!(req_header(&req, "x-product"), Some("SaaS"));
        assert_eq!(req_header(&req, "x-user-id"), Some("uid-1"));
        assert_eq!(req_header(&req, "x-domain"), Some("www.workbuddy.cn"));
        let rid = req_header(&req, "x-request-id").expect("带 X-Request-ID");
        assert_eq!(rid.len(), 32);
        assert!(rid.bytes().all(|b| b.is_ascii_hexdigit()));
        // 5.14.2 实抓：续期带 X-IDE-Version / X-Product-Version，但仍不带 X-IDE-Name/Type，不伪造设备指纹头。
        assert_eq!(req_header(&req, "x-ide-version"), Some("5.14.2"));
        assert_eq!(req_header(&req, "x-product-version"), Some("5.14.2"));
        assert_eq!(req_header(&req, "x-ide-name"), None);
        assert_eq!(req_header(&req, "x-ide-type"), None);
        assert_eq!(req_header(&req, "x-request-trace-id"), None);
        assert_eq!(req_header(&req, "x-device-token"), None);
    }

    #[test]
    fn code_cn_token_refresh_request_matches_plugin_refresh_source() {
        let client = reqwest::Client::new();
        let builder = token_refresh_request(
            &client,
            BuddyPlatform::CodebuddyCn,
            "acc-tok",
            "ref-tok",
            Some("www.codebuddy.cn"),
            Some("uid-9"),
        );
        let req = builder.build().expect("构建 Code CN 刷新请求");
        assert_eq!(
            req.url().as_str(),
            "https://copilot.tencent.com/v2/plugin/auth/token/refresh"
        );
        assert_eq!(body_str(&req), Some("{}"));
        assert_eq!(req_header(&req, "content-type"), Some("application/json"));
        assert_eq!(
            req_header(&req, "user-agent"),
            Some(outbound_ua::code_cn_ua().as_str())
        );
        assert_eq!(req_header(&req, "authorization"), Some("Bearer acc-tok"));
        assert_eq!(req_header(&req, "x-refresh-token"), Some("ref-tok"));
        assert_eq!(req_header(&req, "x-auth-refresh-source"), Some("plugin"));
        assert_eq!(req_header(&req, "x-user-id"), Some("uid-9"));
        assert_eq!(req_header(&req, "x-domain"), Some("www.codebuddy.cn"));
        assert_eq!(req_header(&req, "x-ide-name"), Some("CodeBuddyIDE"));
        assert_eq!(req_header(&req, "x-ide-type"), Some("CodeBuddyIDE"));
        assert_eq!(req_header(&req, "x-ide-version"), Some("5.1.1"));
        assert_eq!(req_header(&req, "x-product-version"), Some("5.1.1"));
        assert_eq!(req_header(&req, "x-env-id"), Some("production"));
        assert_eq!(req_header(&req, "x-product"), Some("SaaS"));
        assert_eq!(req_header(&req, "x-client-version"), None);
        assert_eq!(req_header(&req, "x-device-token"), None);
        assert_uuid_v4_shape(req_header(&req, "x-request-trace-id").expect("带 Trace ID"));
    }

    #[test]
    fn token_refresh_url_handles_blank_and_scheme_prefixed_domain() {
        assert_eq!(
            token_refresh_url(BuddyPlatform::Workbuddy, None),
            "https://www.workbuddy.cn/v2/plugin/auth/token/refresh"
        );
        assert_eq!(
            token_refresh_url(BuddyPlatform::Workbuddy, Some("  ")),
            "https://www.workbuddy.cn/v2/plugin/auth/token/refresh"
        );
        assert_eq!(
            token_refresh_url(BuddyPlatform::Workbuddy, Some("https://www.workbuddy.ai/")),
            "https://www.workbuddy.ai/v2/plugin/auth/token/refresh"
        );
        assert_eq!(
            token_refresh_url(BuddyPlatform::CodebuddyCn, Some("www.codebuddy.cn")),
            "https://copilot.tencent.com/v2/plugin/auth/token/refresh"
        );
    }
}
