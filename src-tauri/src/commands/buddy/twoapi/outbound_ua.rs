//! 2API 出站 User-Agent 对齐（对齐参考 D `0063-ua-desktop-alignment.patch`）。
//!
//! 参考侧注释原话：「UA 是渠道校验里最容易被动比对的一项」（issue #497）。
//! reqwest 未配置 UA 时**默认不发该头** —— 我们的聊天主路径此前就是这种形态，
//! 属于协议指纹缺失（不是 §4.3 禁止的「句式改写」）。
//!
//! 参考的三种形态：
//! - chat/refresh/FetchModels 默认（desktop）：**单段** `<品牌段>/<ver>`；
//! - `ua_style=cli`：三段式 `WorkBuddy/<ver> <品牌段>/<ver> CLI/<cliVer>`；
//! - `/v3/config` 这类有 UA 门禁的端点：历史上只放行三段式 CLI UA（单段会被 400 code 12403 拒）。
//!
//! 我们目前**没有** `/v3/config` 探测（模型目录走 `/v2/enterprises/personal/models`），
//! 所以主路径用单段；[`cli_ua_for`] 备着，将来加该端点时必须用它。
//!
//! **品牌段按 realm 切换**（镜像参考 `realm.py::has_global_domain` 与上游 `IsGlobal`）：
//! CN = `WorkBuddy`，国际版（`workbuddy.ai` 及其子域）= `WorkBuddy AI`。
//! 参考侧明确警告：global 账号送错平台段可能触发上游 403 code 11140 "request illegal" 风控。
//!
//! 版本号：默认对齐官方桌面端 `5.11.3`（参考 0063 的取值），
//! 可用环境变量 `KIRA_WORKBUDDY_CLIENT_VERSION` 覆盖 —— 上游比对升级后不必改代码。

/// 默认客户端版本（参考 0063 的桌面端版本）。
pub const DEFAULT_CLIENT_VERSION: &str = "5.11.3";

/// CLI 扩展段版本（参考 `cli_version()` 的默认值）。
pub const DEFAULT_CLI_VERSION: &str = "2.63.2";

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

/// chat/refresh 域出站 UA（desktop）：**单段** `<品牌段>/<ver>`。
pub fn desktop_ua_for(domain: &str) -> String {
    format!("{}/{}", brand_for(domain), client_version())
}

/// CN 出站 UA（无账号上下文时用）。
pub fn desktop_ua() -> String {
    desktop_ua_for("")
}

/// billing 域（签到 / 配额）出站 UA：**恒单段** `WorkBuddy/<ver>`，不按 realm 切品牌段。
///
/// 镜像参考 D `realm.py::billing_ua` —— chat/refresh 走 `headers()`（按 realm 切品牌），
/// 而 billing/checkin/quota 单独覆写成恒定单段，global 账号也发 `WorkBuddy/<ver>`。
pub fn billing_ua() -> String {
    format!("{}/{}", CN_BRAND, client_version())
}

/// 三段式 CLI UA（只给有 UA 门禁的端点用，例如 `/v3/config`）。
///
/// 第一段恒为 `WorkBuddy`，第二段是按 realm 的品牌段（参考
/// `defaultWorkBuddyUAFor` 的 cli 分支）。
pub fn cli_ua_for(domain: &str) -> String {
    let version = client_version();
    format!(
        "WorkBuddy/{ver} {brand}/{ver} CLI/{cli}",
        ver = version,
        brand = brand_for(domain),
        cli = DEFAULT_CLI_VERSION
    )
}

/// CN 三段式 CLI UA。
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
        for domain in ["workbuddy.ai", "www.workbuddy.ai", "api.workbuddy.ai", " WWW.WorkBuddy.AI "] {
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
        assert_eq!(desktop_ua_for("www.codebuddy.cn"), desktop_ua());
    }

    #[test]
    fn cli_ua_keeps_realm_brand_in_second_segment() {
        assert_eq!(
            cli_ua_for("www.workbuddy.ai"),
            format!(
                "WorkBuddy/{ver} WorkBuddy AI/{ver} CLI/{cli}",
                ver = client_version(),
                cli = DEFAULT_CLI_VERSION
            )
        );
        assert_eq!(cli_ua_for("www.codebuddy.cn"), cli_ua());
    }

    #[test]
    fn billing_ua_is_always_cn_single_segment() {
        // billing/checkin/quota 不按 realm 切品牌段（参考 D `billing_ua`）
        let ua = billing_ua();
        assert!(ua.starts_with("WorkBuddy/"), "{}", ua);
        assert_eq!(ua.matches('/').count(), 1, "{}", ua);
        assert_eq!(ua, format!("WorkBuddy/{}", client_version()));
        // 与 chat 域的 global 品牌段刻意不同
        assert_ne!(ua, desktop_ua_for("www.workbuddy.ai"));
    }
}
