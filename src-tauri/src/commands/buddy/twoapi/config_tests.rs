use super::*;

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

#[test]
fn display_name_prefers_nickname_then_email_then_uid() {
    // 面板的「当前账号」给人看：昵称 → 邮箱 → uid（都没有才退 uid）
    let mut a = account();
    assert_eq!(a.display_name(), "小明");
    a.nickname = "   ".into(); // 空白昵称视为没有
    assert_eq!(a.display_name(), "ming@example.com");
    a.email = String::new();
    assert_eq!(a.display_name(), "uid-1", "昵称与邮箱都没有时回落 uid");
}

#[test]
fn account_display_prefers_buddy_remark_matched_by_uid_or_email() {
    use std::collections::BTreeMap;
    let base = super::super::models::BuddyAccount {
        id: "wb_1".into(),
        uid: Some("uid-1".into()),
        email: "MING@example.com".into(),
        ..Default::default()
    };
    let mut remarks = BTreeMap::new();
    remarks.insert("wb_1".to_string(), "  工作号  ".to_string());
    // 即便登录态昵称、邮箱都有值，账号备注仍优先展示。
    assert_eq!(
        account_display_with(&account(), &[base.clone()], &remarks),
        "工作号"
    );
    // 备注为空时回落到登录态昵称 > 邮箱 > uid。
    remarks.insert("wb_1".to_string(), "   ".to_string());
    assert_eq!(
        account_display_with(&account(), &[base.clone()], &remarks),
        "小明"
    );
    assert_eq!(account_display_with(&account(), &[], &remarks), "小明");
    // uid 为空时按邮箱大小写不敏感匹配。
    let mut by_email = account();
    by_email.uid = String::new();
    by_email.nickname = String::new();
    remarks.insert("wb_1".to_string(), "邮箱匹配备注".to_string());
    assert_eq!(
        account_display_with(&by_email, &[base], &remarks),
        "邮箱匹配备注"
    );
}

#[test]
fn proxy_config_points_at_workbuddy_backend() {
    let cfg = build_proxy_config(8788, &account(), "test-token");
    assert_eq!(cfg.listen_port, 8788);
    assert_eq!(cfg.upstream_base_url, "https://copilot.tencent.com/v2");
    assert!(cfg.inbound_protocols.contains(&"anthropic".to_string()));
    assert!(cfg.inbound_protocols.contains(&"openai".to_string()));
    assert!(
        cfg.upstream_api_key.is_empty(),
        "鉴权由 headers 承担，不填 provider key"
    );
    assert_eq!(
        cfg.upstream_include_v1,
        Some(false),
        "base 以 /v2 结尾，必须关掉 include_v1，否则会拼出 /v2/v1/chat/completions 而 404"
    );
    // 端到端钉死最终 URL：/v2/chat/completions，而不是 /v2/v1/chat/completions
    let (url, auth_name) = crate::proxy::upstream::resolve_url(
        "openai",
        &cfg.upstream_base_url,
        "hy3",
        true,
        cfg.upstream_include_v1,
    );
    assert_eq!(url, "https://copilot.tencent.com/v2/chat/completions");
    assert_eq!(auth_name, "Authorization");
    assert!(
        cfg.models_filter_non_chat,
        "后端目录混着图像模型，不过滤客户端会枚举到却调不通"
    );
    // 过滤规则只有一份：/v1/models 的归一化与 preflight 的 parse_catalog 必须一致
    let raw = serde_json::json!({"data":{"models":[
        {"id":"hy3"},
        {"id":"hunyuan-image-alpha","tags":["text-to-image"]},
        {"id":"space-bunny"}
    ]}});
    let via_proxy =
        crate::proxy::convert::normalize_models_response(raw.clone(), cfg.models_filter_non_chat);
    let via_preflight = crate::commands::buddy::twoapi::upstream::parse_catalog(&raw);
    let proxy_ids: Vec<String> = via_proxy["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["id"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(proxy_ids, via_preflight, "两条路径的过滤结果必须一致");
    assert_eq!(proxy_ids, vec!["hy3", "space-bunny"]);
    assert!(
        cfg.force_upstream_stream,
        "WorkBuddy 后端只收流式，必须强制对上游发流式（客户端要非流式时代理侧聚合）"
    );
}

#[test]
fn proxy_config_carries_all_five_auth_headers() {
    let cfg = build_proxy_config(8788, &account(), "test-token");
    let get = |name: &str| {
        cfg.upstream_headers
            .iter()
            .find(|h| h.key.eq_ignore_ascii_case(name))
            .map(|h| h.value.clone())
    };
    assert_eq!(get("Authorization").as_deref(), Some("Bearer tok-abc"));
    assert_eq!(get("X-User-Id").as_deref(), Some("uid-1"));
    assert_eq!(get("X-Enterprise-Id").as_deref(), Some("ent-1"));
    assert_eq!(get("X-Tenant-Id").as_deref(), Some("ent-1"));
    assert_eq!(get("X-Domain").as_deref(), Some("www.workbuddy.cn"));
    // 头族本身（含 UA / X-IDE-Version）在 `headers` 模块里测；这里只钉「配置真的用了它」。
    assert!(get("User-Agent").is_some(), "UA 族必须随配置注入");
    assert!(
        crate::proxy::headers::has_authorization(&cfg.upstream_headers),
        "显式带 Authorization 时 proxy 不应再注入 provider key"
    );
}

#[test]
fn switching_account_changes_header_values_only() {
    let a = build_proxy_config(8788, &account(), "test-token");
    let mut b_account = account();
    b_account.uid = "uid-2".into();
    b_account.access_token = "tok-xyz".into();
    let b = build_proxy_config(8788, &b_account, "test-token");
    let uid_of = |c: &ProxyConfig| {
        c.upstream_headers
            .iter()
            .find(|h| h.key == "X-User-Id")
            .map(|h| h.value.clone())
    };
    assert_eq!(uid_of(&a).as_deref(), Some("uid-1"));
    assert_eq!(uid_of(&b).as_deref(), Some("uid-2"), "切号后鉴权头要跟着换");
    assert_eq!(a.listen_port, b.listen_port, "切号不需要换端口/重启");
}

#[test]
fn global_account_gets_international_ua_brand() {
    let mut global = account();
    global.domain = "www.workbuddy.ai".into();
    let cfg = build_proxy_config(8788, &global, "test-token");
    let ua = cfg
        .upstream_headers
        .iter()
        .find(|h| h.key.eq_ignore_ascii_case("User-Agent"))
        .map(|h| h.value.clone())
        .expect("必须带 User-Agent");
    assert!(ua.contains("WorkBuddy AI/"), "{ua}");
}

#[test]
fn proxy_config_hardens_against_upstream_risk() {
    let cfg = build_proxy_config(8788, &account(), "local-token");
    assert_eq!(cfg.auth_token, "local-token", "入站必须携带令牌");
    assert!(!cfg.allow_unauthenticated, "2API 不再允许无鉴权访问");
    assert!(
        cfg.channel_check_alt_base_url.is_none(),
        "D2/D22 渠道兜底（换路径 + system 搬运）必须关闭，风控错误原样透传"
    );
    assert_eq!(cfg.source, "2api");
    assert_eq!(cfg.tool_id, crate::commands::ai::usage::tool_ids::BUDDY2API);
    assert!(cfg.single_retry, "每请求最多只允许一次兜底重试");
    assert!(!cfg.optimizer_enabled, "优化器会改写请求体，2API 停用");
    assert!(!cfg.rectifier_thinking_budget);
    assert!(!cfg.rectifier_thinking_signature);
    assert!(!cfg.rectifier_media_fallback);
    assert!(!cfg.rectifier_media_heuristic);
    assert!(!cfg.rectifier_protocol_mismatch);
    assert!(cfg.rectifier_tool_enum_type, "纯增量 schema 修正保留");
    assert!(cfg.rectifier_toolcall_dialect, "响应侧方言解析保留");
}

#[test]
fn preflight_passes_only_when_all_three_checks_pass() {
    let ok = run_preflight(&PreflightInputs {
        key: Ok("secret".into()),
        account: Ok(account()),
        catalog: Ok(31),
    });
    assert!(ok.ok, "三项全过应通过：{}", ok.message);
    assert_eq!(ok.checks.len(), 3);
    assert!(ok.message.is_empty());
}

#[test]
fn preflight_reports_key_failure_with_reason() {
    // 密钥拿不到 → 拒绝启动，并把原因带出来（今天的故障就是这样难以定位）
    let r = run_preflight(&PreflightInputs {
        key: Err("无法获取 WorkBuddy at-rest 密钥（loggerGet）。已试路径：D:\\x".into()),
        account: Ok(account()),
        catalog: Ok(31),
    });
    assert!(!r.ok);
    assert!(r.message.contains("密钥"), "{}", r.message);
    assert!(
        r.message.contains("已试路径"),
        "要带已试路径：{}",
        r.message
    );
}

#[test]
fn preflight_fails_on_empty_catalog() {
    let r = run_preflight(&PreflightInputs {
        key: Ok("s".into()),
        account: Ok(account()),
        catalog: Ok(0),
    });
    assert!(!r.ok, "模型列表为空也算后端不可用");
    assert!(r.message.contains("后端"), "{}", r.message);
}

#[test]
fn preflight_collects_every_failure_not_just_the_first() {
    let r = run_preflight(&PreflightInputs {
        key: Err("密钥拿不到".into()),
        account: Err("登录态读不了".into()),
        catalog: Err("网络不通".into()),
    });
    assert!(!r.ok);
    assert_eq!(r.checks.iter().filter(|c| !c.ok).count(), 3);
    assert!(
        r.message.contains("密钥") && r.message.contains("登录态") && r.message.contains("后端")
    );
}
