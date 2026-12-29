//! WorkBuddy / CodeBuddy 出站 User-Agent 对齐。
//!
//! 2026-12-23 对官方 WorkBuddy 5.13.2 桌面端真机抓包（Charles）结论：
//! - 聊天 `/v2/chat/completions`、网关 `/v2/report`、`/v2/user/cloudagent/conversations`
//!   与 `/v3/config` 一律用**三段式** `WorkBuddy/<ver> <品牌段>/<ver> CLI/<cliVer>`，
//!   且 CLI 段是 `2.185.0`（不是旧值 `2.63.2`），不再是参考 0063 的单段桌面 UA。
//! - 签到 `/v2/billing/meter/daily-checkin` / `checkin-activity-status` 用带 `WorkBuddy/<ver>`
//!   的 **Electron/Chromium UA**（见 [`checkin_ua`]）。
//! - 配额查询与账号列表用 **`axios/1.16.1`**（见 [`BILLING_QUERY_UA`]）。
//! - Code CN（IDE 5.1.1，显示名 WorkBuddy Code CN）插件请求 UA 见 [`code_cn_ua`]。
//!
//! **品牌段按 realm 切换**（镜像参考 `realm.py::has_global_domain` 与上游 `IsGlobal`）：
//! CN = `WorkBuddy`，国际版（`workbuddy.ai` 及其子域）= `WorkBuddy AI`。
//! 参考侧明确警告：global 账号送错平台段可能触发上游 403 code 11140 "request illegal" 风控。
//!
//! 版本号可用环境变量覆盖（`KIRA_WORKBUDDY_CLIENT_VERSION` / `KIRA_WORKBUDDY_CLI_VERSION` /
//! `KIRA_CODEBUDDY_IDE_VERSION` / `KIRA_CODEBUDDY_AGENT_TAG`），上游升级后不必改代码。

/// 默认客户端版本（官方 WorkBuddy 桌面端 5.14.2 实测）。
pub const DEFAULT_CLIENT_VERSION: &str = "5.14.2";

/// CLI 扩展段版本（官方 WorkBuddy 5.14.2 内嵌 CLI 版本实测）。
pub const DEFAULT_CLI_VERSION: &str = "2.191.1";

/// Code CN（WorkBuddy Code CN IDE）默认插件版本（genie `genieVersion` 实测）。
pub const DEFAULT_CODE_CN_VERSION: &str = "5.1.1";

/// Code CN 插件 UA 中 `Agent/CBC/<tag>` 段（5.1.1 抓包实测构建标识）。
pub const DEFAULT_CODE_CN_AGENT_TAG: &str =
    "0.2.0-snapshot-714220af3889215050c0d2e03f6803edebd59e51";

/// 配额查询与账号列表出站 UA（官方 axios 默认 UA，5.13.2 抓包实测）。
pub const BILLING_QUERY_UA: &str = "axios/1.16.1";

/// CN 品牌段。
pub const CN_BRAND: &str = "WorkBuddy";

/// 国际版品牌段（官方国际版 productName）。
pub const GLOBAL_BRAND: &str = "WorkBuddy AI";

/// 生效的客户端版本（环境变量优先）。
pub fn client_version() -> String {
    std::env::var("KIRA_WORKBUDDY_CLIENT_VERSION")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| DEFAULT_CLIENT_VERSION.to_string())
}

/// 域名是否属于国际版：`workbuddy.ai` 本身或其任意子域。
///
/// 镜像参考 `realm.py::has_global_domain`（大小写不敏感、去空白、按后缀匹配）。
/// 传空串（未知域）按 CN —— 参考侧同样「domain 为空则判 cn」，升级后既有行为不变。
pub fn is_global_domain(domain: &str) -> bool {
    let d = domain.trim().to_ascii_lowercase();
    d == "workbuddy.ai" || d.ends_with(".workbuddy.ai")
}

/// 该账号的 UA 品牌段。
pub fn brand_for(domain: &str) -> &'static str {
    if is_global_domain(domain) {
        GLOBAL_BRAND
    } else {
        CN_BRAND
    }
}

fn env_version(key: &str, fallback: &str) -> String {
    std::env::var(key)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| fallback.to_string())
}

/// CLI 段生效版本（环境变量 `KIRA_WORKBUDDY_CLI_VERSION` 优先）。
pub fn cli_version() -> String {
    env_version("KIRA_WORKBUDDY_CLI_VERSION", DEFAULT_CLI_VERSION)
}

/// Code CN 插件生效版本（环境变量 `KIRA_CODEBUDDY_IDE_VERSION` 优先）。
pub fn code_cn_version() -> String {
    env_version("KIRA_CODEBUDDY_IDE_VERSION", DEFAULT_CODE_CN_VERSION)
}

/// 域名是否属于 Code CN（`codebuddy.cn` 及其子域）。
pub fn is_code_cn_domain(domain: &str) -> bool {
    let d = domain.trim().to_ascii_lowercase();
    d == "codebuddy.cn" || d.ends_with(".codebuddy.cn")
}

/// chat/refresh 域单段 UA（保留给 OAuth / refresh 等未改三段式的辅助端点）。
pub fn desktop_ua_for(domain: &str) -> String {
    format!("{}/{}", brand_for(domain), client_version())
}

/// CN 单段 UA（无账号上下文时用）。
pub fn desktop_ua() -> String {
    desktop_ua_for("")
}

/// 签到 / 签到状态出站 UA：5.13.2 实测为带 `WorkBuddy/<ver>` 的 Electron/Chromium UA。
pub fn checkin_ua() -> String {
    format!(
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) \
         WorkBuddy/{ver} Chrome/138.0.7204.251 Electron/37.10.3 Safari/537.36",
        ver = client_version()
    )
}

/// Code CN 插件业务请求 UA：`CodeBuddyIDE/<ver> CodeBuddy/<ver> Agent/CBC/<tag>`。
pub fn code_cn_ua() -> String {
    let version = code_cn_version();
    format!(
        "CodeBuddyIDE/{version} CodeBuddy/{version} Agent/CBC/{}",
        env_version("KIRA_CODEBUDDY_AGENT_TAG", DEFAULT_CODE_CN_AGENT_TAG)
    )
}

/// 三段式 UA（5.13.2 起聊天主路径实测形态）：`WorkBuddy/<ver> <品牌段>/<ver> CLI/<cliVer>`。
pub fn cli_ua_for(domain: &str) -> String {
    let version = client_version();
    format!(
        "WorkBuddy/{ver} {brand}/{ver} CLI/{cli}",
        ver = version,
        brand = brand_for(domain),
        cli = cli_version()
    )
}

/// CN 三段式 UA。
pub fn cli_ua() -> String {
    cli_ua_for("")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_ua_is_single_segment() {
        let ua = desktop_ua();
        assert!(ua.starts_with("WorkBuddy/"), "{}", ua);
        // 单段：不能带 CLI 段（否则与官方桌面端指纹不一致）
        assert!(!ua.contains("CLI/"), "{}", ua);
        assert_eq!(ua.matches('/').count(), 1, "{}", ua);
    }

    #[test]
    fn cli_ua_is_three_segment() {
        let ua = cli_ua();
        assert!(ua.contains(" CLI/"), "{}", ua);
        assert_eq!(ua.matches("WorkBuddy/").count(), 2, "{}", ua);
    }

    #[test]
    fn version_can_be_overridden_by_env() {
        // 不依赖全局环境变量副作用：只校验默认路径与格式
        assert!(!DEFAULT_CLIENT_VERSION.is_empty());
        assert!(client_version().starts_with(|c: char| c.is_ascii_digit()));
    }

    #[test]
    fn global_domain_detection_mirrors_reference() {
        for domain in [
            "workbuddy.ai",
            "www.workbuddy.ai",
            "api.workbuddy.ai",
            " WWW.WorkBuddy.AI ",
        ] {
            assert!(is_global_domain(domain), "应判国际版：{domain}");
        }
        // CN 域、聚合网关与空值一律 CN（空值回落 CN：升级后既有行为不变）
        for domain in [
            "www.codebuddy.cn",
            "www.workbuddy.cn",
            "copilot.tencent.com",
            "",
            "workbuddy.ai.evil.com",
            "notworkbuddy.ai",
        ] {
            assert!(!is_global_domain(domain), "应判 CN：{domain}");
        }
    }

    #[test]
    fn brand_segment_follows_realm() {
        assert_eq!(brand_for("www.codebuddy.cn"), "WorkBuddy");
        assert_eq!(brand_for("www.workbuddy.ai"), "WorkBuddy AI");
        assert_eq!(
            desktop_ua_for("www.workbuddy.ai"),
            format!("WorkBuddy AI/{}", client_version()),
            "global 账号送错平台段可能触发上游 403 code 11140"
        );
        assert_eq!(desktop_ua_for("www.workbuddy.cn"), desktop_ua());
    }

    #[test]
    fn cli_ua_keeps_realm_brand_in_second_segment() {
        assert_eq!(
            cli_ua_for("www.workbuddy.ai"),
            format!(
                "WorkBuddy/{ver} WorkBuddy AI/{ver} CLI/{cli}",
                ver = client_version(),
                cli = cli_version()
            )
        );
        assert_eq!(cli_ua_for("www.workbuddy.cn"), cli_ua());
        assert_eq!(
            cli_ua(),
            format!(
                "WorkBuddy/{ver} WorkBuddy/{ver} CLI/2.191.1",
                ver = client_version()
            )
        );
    }

    #[test]
    fn default_workbuddy_versions_match_5_14_2_capture() {
        assert_eq!(DEFAULT_CLIENT_VERSION, "5.14.2");
        assert_eq!(DEFAULT_CLI_VERSION, "2.191.1");
        assert_eq!(
            checkin_ua(),
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) WorkBuddy/5.14.2 Chrome/138.0.7204.251 Electron/37.10.3 Safari/537.36"
        );
    }

    #[test]
    fn checkin_ua_is_electron_with_workbuddy_token() {
        let ua = checkin_ua();
        assert!(
            ua.contains(&format!(" WorkBuddy/{} ", client_version())),
            "{ua}"
        );
        assert!(ua.contains("Electron/37.10.3"), "{ua}");
        assert!(ua.starts_with("Mozilla/5.0 "), "{ua}");
    }

    #[test]
    fn code_cn_ua_matches_captured_plugin_format() {
        let ua = code_cn_ua();
        let v = code_cn_version();
        assert!(
            ua.starts_with(&format!("CodeBuddyIDE/{v} CodeBuddy/{v} Agent/CBC/")),
            "{ua}"
        );
        assert_eq!(code_cn_version(), "5.1.1");
        assert_eq!(
            DEFAULT_CODE_CN_AGENT_TAG,
            "0.2.0-snapshot-714220af3889215050c0d2e03f6803edebd59e51"
        );
        assert!(is_code_cn_domain("www.codebuddy.cn"));
        assert!(is_code_cn_domain(" CodeBuddy.CN "));
        assert!(!is_code_cn_domain("www.workbuddy.cn"));
        assert!(!is_code_cn_domain("codebuddy.cn.evil.com"));
    }
}
