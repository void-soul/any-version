//! WorkBuddy 后端的出站请求头：5 个鉴权头 + 2 个客户端指纹头（UA 族，D21）。
//!
//! 从 `twoapi/mod.rs` 抽出来的原因：聊天、预检（模型目录探测）、账号热更新三处共用同一份头，
//! 放在 `mod.rs` 里既让那个文件越过行数基线，也让「头变了要同步三处」变得容易漏。
//!
//! UA 是渠道校验里最容易被动比对的一项（参考 0063 / issue #497）：reqwest 不配 UA 时
//! **默认不发该头**，等于少一段协议指纹。这里补桌面端单段 UA 与 `X-IDE-Version`；
//! 若将来接入 `/v3/config` 这类有 UA 门禁的端点，必须改用
//! [`outbound_ua::cli_ua_for`]（单段会被 400 code 12403 拒）。

use super::{credentials, outbound_ua};
use crate::proxy::types::UpstreamHeader;

/// WorkBuddy 后端要求的 5 个鉴权头 + 2 个客户端指纹头。
pub fn workbuddy_headers(account: &credentials::Account) -> Vec<UpstreamHeader> {
    vec![
        UpstreamHeader {
            key: "Authorization".to_string(),
            value: format!("Bearer {}", account.access_token),
        },
        UpstreamHeader {
            key: "X-User-Id".to_string(),
            value: account.uid.clone(),
        },
        UpstreamHeader {
            key: "X-Enterprise-Id".to_string(),
            value: account.enterprise_id.clone(),
        },
        UpstreamHeader {
            key: "X-Tenant-Id".to_string(),
            value: account.enterprise_id.clone(),
        },
        UpstreamHeader {
            key: "X-Domain".to_string(),
            value: account.domain.clone(),
        },
        UpstreamHeader {
            key: "User-Agent".to_string(),
            value: outbound_ua::desktop_ua_for(&account.domain),
        },
        UpstreamHeader {
            key: "X-IDE-Version".to_string(),
            value: outbound_ua::client_version(),
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account() -> credentials::Account {
        credentials::Account {
            uid: "uid-1".into(),
            nickname: "小明".into(),
            email: "ming@example.com".into(),
            enterprise_id: "ent-1".into(),
            domain: "www.codebuddy.cn".into(),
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
    fn carries_all_five_auth_headers() {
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
            Some("www.codebuddy.cn")
        );
    }

    #[test]
    fn carries_desktop_ua_and_ide_version() {
        let headers = workbuddy_headers(&account());
        let ua = header_of(&headers, "User-Agent").expect("必须带 User-Agent");
        assert_eq!(ua, outbound_ua::desktop_ua_for("www.codebuddy.cn"));
        assert!(ua.starts_with("WorkBuddy/"), "{ua}");
        assert!(!ua.contains("CLI/"), "chat 域用单段桌面端 UA：{ua}");
        assert_eq!(
            header_of(&headers, "X-IDE-Version").as_deref(),
            Some(outbound_ua::client_version().as_str())
        );
    }

    #[test]
    fn global_account_gets_international_ua_brand() {
        let mut global = account();
        global.domain = "www.workbuddy.ai".into();
        let headers = workbuddy_headers(&global);
        let ua = header_of(&headers, "User-Agent").expect("必须带 User-Agent");
        assert_eq!(
            ua,
            outbound_ua::desktop_ua_for("www.workbuddy.ai"),
            "global 账号送错平台段可能触发上游 403 code 11140"
        );
        assert!(ua.starts_with("WorkBuddy AI/"), "{ua}");
    }
}
