//! WorkBuddy 后端 2API 出站请求头（按官方桌面端 5.13.2 真机抓包对齐）。
//!
//! 从 `twoapi/mod.rs` 抽出来供聊天、模型目录预检、账号热更新、刷新四处共用。
//!
//! 5.13.2 桌面端 `/v2/chat/completions` 实测头族要点：
//! - `User-Agent` 为三段式 `WorkBuddy/<ver> WorkBuddy/<ver> CLI/<cliVer>`（不再单段）；
//! - `X-IDE-Name` / `X-IDE-Type` = `WorkBuddy`，`X-IDE-Version` = 客户端版本；
//! - `X-Client-Version` / `X-Client-Platform: windows` / `X-Client-Product: WorkBuddy`；
//! - `X-Product: SaaS`、`X-Private-Data: true`、`X-Auth-Method: bearer`、`Accept: application/json`；
//! - `X-Userinfo`：标准 base64 的 `{"uin":...,"token_source":"bearer"}`（uin 取 JWT `uin`/`sub` 或账号 uid）；
//! - `X-Enterprise-Id` / `X-Tenant-Id` 仅非空时发送（个人账号官方不发空串头）；
//! - 官方 5.13.2 不发 `X-Machine-ID` / `X-Session-ID`，这里同步不再注入。
//!
//! 注意：2API 只读 WorkBuddy 桌面端登录态，因此这里恒为 WorkBuddy 身份族；
//! Code CN（IDE 插件）身份族在 Buddy 面板 `api/` 侧按 `BuddyPlatform::CodebuddyCn` 区分。
//! 官方仍发的 `X-Device-Token` 来自图灵 SDK 动态签发，Kira 不伪造、留空不发。

use super::{credentials, outbound_ua};
use crate::proxy::types::UpstreamHeader;
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};

fn header(key: &str, value: impl Into<String>) -> UpstreamHeader {
    UpstreamHeader {
        key: key.to_string(),
        value: value.into(),
    }
}

/// WorkBuddy 2API 出站头：鉴权 + 5.13.2 桌面端指纹 + 非空企业头 + `X-Userinfo`。
pub fn workbuddy_headers(account: &credentials::Account) -> Vec<UpstreamHeader> {
    let domain = workbuddy_domain(account);
    let brand = outbound_ua::brand_for(&domain);
    let version = outbound_ua::client_version();
    let mut headers = vec![
        header("Authorization", format!("Bearer {}", account.access_token)),
        header("User-Agent", outbound_ua::cli_ua_for(&domain)),
        header("X-IDE-Version", version.clone()),
        header("X-IDE-Name", brand),
        header("X-IDE-Type", brand),
        header("X-Client-Version", version),
        header("X-Client-Platform", "windows"),
        header("X-Client-Product", brand),
        header("X-Product", "SaaS"),
        header("X-Private-Data", "true"),
        header("X-Auth-Method", "bearer"),
        header("Accept", "application/json"),
        header("X-Domain", domain),
    ];
    if !account.uid.trim().is_empty() {
        headers.push(header("X-User-Id", account.uid.trim()));
    }
    if !account.enterprise_id.trim().is_empty() {
        headers.push(header("X-Enterprise-Id", account.enterprise_id.trim()));
        headers.push(header("X-Tenant-Id", account.enterprise_id.trim()));
    }
    if let Some(userinfo) = userinfo_header_value(&account.access_token, &account.uid) {
        headers.push(header("X-Userinfo", userinfo));
    }
    headers
}

/// WorkBuddy 账号的 `X-Domain`：官方 5.13.2 桌面端恒用 `www.workbuddy.cn`（CN），
/// 即使登录文件里 `domain` 还是历史 issuer 域 `www.codebuddy.cn`；global 域保留原值。
fn workbuddy_domain(account: &credentials::Account) -> String {
    let d = account.domain.trim();
    if d.is_empty()
        || outbound_ua::is_code_cn_domain(d)
        || d.eq_ignore_ascii_case("copilot.tencent.com")
    {
        "www.workbuddy.cn".to_string()
    } else {
        d.to_string()
    }
}

/// 构造 `X-Userinfo`（标准 base64 JSON `{"uin":...,"token_source":"bearer"}`）。
/// `uin` 优先取 JWT `uin` claim，其次 JWT `sub`（5.13.2 实测 `sub` 即 user id），
/// 解不出 JWT 时回落传入的账号 `uid`；全空则不发送该头。
pub fn userinfo_header_value(access_token: &str, uid: &str) -> Option<String> {
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let claim_uin = access_token
        .split('.')
        .nth(1)
        .and_then(|seg| URL_SAFE_NO_PAD.decode(seg.trim_end_matches('=')).ok())
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .and_then(|v| {
            let pick = |key: &str| match v.get(key) {
                Some(serde_json::Value::String(s)) if !s.trim().is_empty() => {
                    Some(s.trim().to_string())
                }
                Some(serde_json::Value::Number(n)) => Some(n.to_string()),
                _ => None,
            };
            pick("uin").or_else(|| pick("sub"))
        });
    let uin = claim_uin.unwrap_or_else(|| uid.trim().to_string());
    if uin.is_empty() {
        return None;
    }
    Some(B64.encode(serde_json::json!({"uin": uin, "token_source": "bearer"}).to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;

    fn account() -> credentials::Account {
        credentials::Account {
            uid: "uid-1".into(),
            nickname: "小明".into(),
            email: "ming@example.com".into(),
            enterprise_id: "ent-1".into(),
            domain: "www.workbuddy.cn".into(),
            access_token: "tok-abc".into(),
            refresh_token: "ref".into(),
            expires_at_ms: 0,
        }
    }

    fn header_of(headers: &[UpstreamHeader], name: &str) -> Option<String> {
        headers
            .iter()
            .find(|h| h.key.eq_ignore_ascii_case(name))
            .map(|h| h.value.clone())
    }

    #[test]
    fn carries_auth_headers_and_omits_blank_enterprise_ids() {
        let headers = workbuddy_headers(&account());
        assert_eq!(
            header_of(&headers, "Authorization").as_deref(),
            Some("Bearer tok-abc")
        );
        assert_eq!(header_of(&headers, "X-User-Id").as_deref(), Some("uid-1"));
        assert_eq!(
            header_of(&headers, "X-Enterprise-Id").as_deref(),
            Some("ent-1")
        );
        assert_eq!(header_of(&headers, "X-Tenant-Id").as_deref(), Some("ent-1"));
        assert_eq!(
            header_of(&headers, "X-Domain").as_deref(),
            Some("www.workbuddy.cn")
        );

        let mut personal = account();
        personal.enterprise_id = "   ".into();
        let headers = workbuddy_headers(&personal);
        assert_eq!(header_of(&headers, "X-Enterprise-Id"), None);
        assert_eq!(header_of(&headers, "X-Tenant-Id"), None);
    }

    #[test]
    fn sends_accept_application_json_like_official_chat() {
        assert_eq!(
            header_of(&workbuddy_headers(&account()), "Accept").as_deref(),
            Some("application/json")
        );
    }

    #[test]
    fn carries_5132_chat_fingerprint_headers() {
        let headers = workbuddy_headers(&account());
        let ua = header_of(&headers, "User-Agent").expect("必须带 User-Agent");
        assert_eq!(
            ua,
            format!(
                "WorkBuddy/{v} WorkBuddy/{v} CLI/2.185.0",
                v = outbound_ua::client_version()
            )
        );
        assert_eq!(
            header_of(&headers, "X-IDE-Version").as_deref(),
            Some(outbound_ua::client_version().as_str())
        );
        assert_eq!(
            header_of(&headers, "X-IDE-Name").as_deref(),
            Some("WorkBuddy")
        );
        assert_eq!(
            header_of(&headers, "X-IDE-Type").as_deref(),
            Some("WorkBuddy")
        );
        assert_eq!(
            header_of(&headers, "X-Client-Version").as_deref(),
            Some(outbound_ua::client_version().as_str())
        );
        assert_eq!(
            header_of(&headers, "X-Client-Platform").as_deref(),
            Some("windows")
        );
        assert_eq!(
            header_of(&headers, "X-Client-Product").as_deref(),
            Some("WorkBuddy")
        );
        assert_eq!(header_of(&headers, "X-Product").as_deref(), Some("SaaS"));
        assert_eq!(
            header_of(&headers, "X-Private-Data").as_deref(),
            Some("true")
        );
        assert_eq!(
            header_of(&headers, "X-Auth-Method").as_deref(),
            Some("bearer")
        );
    }

    #[test]
    fn omits_machine_session_headers_like_official_5132() {
        let headers = workbuddy_headers(&account());
        assert_eq!(header_of(&headers, "X-Machine-ID"), None);
        assert_eq!(header_of(&headers, "X-Session-ID"), None);
    }

    #[test]
    fn legacy_codebuddy_cn_domain_maps_to_workbuddy_cn_domain() {
        let mut legacy = account();
        legacy.domain = "www.codebuddy.cn".into();
        let headers = workbuddy_headers(&legacy);
        assert_eq!(
            header_of(&headers, "X-Domain").as_deref(),
            Some("www.workbuddy.cn")
        );
        assert!(header_of(&headers, "User-Agent")
            .unwrap()
            .starts_with("WorkBuddy/5.13.2 WorkBuddy/5.13.2"));
    }

    #[test]
    fn global_account_gets_international_brand() {
        let mut global = account();
        global.domain = "www.workbuddy.ai".into();
        let headers = workbuddy_headers(&global);
        assert_eq!(
            header_of(&headers, "X-Domain").as_deref(),
            Some("www.workbuddy.ai")
        );
        assert_eq!(
            header_of(&headers, "X-IDE-Name").as_deref(),
            Some("WorkBuddy AI")
        );
        let ua = header_of(&headers, "User-Agent").unwrap();
        assert!(ua.contains("WorkBuddy AI/"), "{ua}");
    }

    #[test]
    fn userinfo_prefers_jwt_uin_then_sub_then_uid() {
        let payload = URL_SAFE_NO_PAD.encode(r#"{"uin":"330113710772","sub":"sub-1"}"#);
        let v = userinfo_header_value(&format!("h.{payload}.s"), "uid-x").unwrap();
        let decoded: serde_json::Value = serde_json::from_slice(&B64.decode(v).unwrap()).unwrap();
        assert_eq!(
            decoded,
            serde_json::json!({"uin": "330113710772", "token_source": "bearer"})
        );

        let payload_sub = URL_SAFE_NO_PAD.encode(r#"{"sub":"sub-only"}"#);
        let v = userinfo_header_value(&format!("h.{payload_sub}.s"), "uid-x").unwrap();
        let decoded: serde_json::Value = serde_json::from_slice(&B64.decode(v).unwrap()).unwrap();
        assert_eq!(decoded["uin"], "sub-only");

        let v = userinfo_header_value("not-jwt", "uid-fallback").unwrap();
        let decoded: serde_json::Value = serde_json::from_slice(&B64.decode(v).unwrap()).unwrap();
        assert_eq!(decoded["uin"], "uid-fallback");
        assert_eq!(userinfo_header_value("not-jwt", "  "), None);
    }
}
