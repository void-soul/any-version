//! 真机探测（**默认不跑**，需要网络与本机 WorkBuddy 登录态）。
//!
//! 跑法：`cargo test --no-default-features --lib -- --ignored twoapi::real_machine_probe --nocapture`
//!
//! 两条探测：
//! 1. `/v3/config` 的 UA 门禁（参考 0068/0071：历史上只放行三段式 CLI UA，单段会 400 code 12403）——
//!    我们目前**没有**接这个端点（模型目录走 `/v2/enterprises/personal/models`），
//!    但要确认「若将来接入必须用 `cli_ua_for`」这句话在当前上游是否仍成立。
//! 2. 2API 端到端：起服务 → 用**目录里的真实可用模型**发流式请求 → 校验 `/v1/models`。
//!    写死 `hy3` 的旧 e2e 在个人免费账号上会被上游拒（code 11158），所以这里按目录取模型。

use super::*;

/// 拉后端模型目录（与预检同一条路径），返回过滤后的聊天模型 id。
async fn catalog_ids(account: &credentials::Account) -> Result<Vec<String>, String> {
    use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
    let url = format!(
        "{}{}",
        upstream::BACKEND_BASE,
        upstream::BACKEND_MODELS_PATH
    );
    let mut map = HeaderMap::new();
    for h in workbuddy_headers(account) {
        let name: HeaderName = h.key.parse().map_err(|_| format!("非法头名：{}", h.key))?;
        let value: HeaderValue = h
            .value
            .parse()
            .map_err(|_| format!("头值非法：{}", h.key))?;
        map.insert(name, value);
    }
    let resp = reqwest::Client::new()
        .get(&url)
        .headers(map)
        .timeout(std::time::Duration::from_secs(20))
        .send()
        .await
        .map_err(|e| format!("网络失败：{e}"))?;
    let status = resp.status();
    let payload: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| format!("响应不是 JSON（HTTP {}）：{e}", status.as_u16()))?;
    Ok(upstream::parse_catalog(&payload))
}

/// `/v3/config` 的 UA 门禁：单段桌面 UA vs 三段式 CLI UA（同一套鉴权头，只换 UA）。
#[tokio::test]
#[ignore = "真机探测：需要网络与本机 WorkBuddy"]
async fn probe_v3_config_ua_gate() {
    use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
    let creds = credentials_instance().expect("凭据");
    let account = creds.current().expect("当前账号");
    eprintln!("[v3-config] uid={} domain={}", account.uid, account.domain);
    for (label, ua) in [
        ("desktop 单段", outbound_ua::desktop_ua_for(&account.domain)),
        ("cli 三段式", outbound_ua::cli_ua_for(&account.domain)),
    ] {
        for path in ["/v3/config", "/console/v3/config"] {
            let mut map = HeaderMap::new();
            for h in workbuddy_headers(&account) {
                let name: HeaderName = h.key.parse().expect("头名");
                let value: HeaderValue = h.value.parse().expect("头值");
                map.insert(name, value);
            }
            map.insert(
                reqwest::header::USER_AGENT,
                HeaderValue::from_str(&ua).expect("UA"),
            );
            let url = format!("{}{}", upstream::BACKEND_BASE, path);
            match reqwest::Client::new()
                .get(&url)
                .headers(map)
                .timeout(std::time::Duration::from_secs(20))
                .send()
                .await
            {
                Ok(resp) => {
                    let status = resp.status();
                    let text = resp.text().await.unwrap_or_default();
                    let code = serde_json::from_str::<serde_json::Value>(&text)
                        .ok()
                        .and_then(|v| v.get("code").and_then(|c| c.as_i64()));
                    eprintln!(
                        "[v3-config] {label:<12} ua={ua}  GET {path} -> HTTP {} code={code:?} body={}",
                        status.as_u16(),
                        text.chars().take(160).collect::<String>()
                    );
                }
                Err(e) => eprintln!("[v3-config] {label} GET {path} 请求失败: {e}"),
            }
        }
    }
}

/// 2API 端到端：起服务 → 用目录里的真实模型发流式请求 → 校验 `/v1/models`。
#[tokio::test]
#[ignore = "真机探测：需要网络与本机 WorkBuddy"]
async fn e2e_chat_with_catalog_model() {
    let creds = credentials_instance().expect("凭据");
    let account = creds.current().expect("当前账号");
    let ids = catalog_ids(&account).await.expect("拉模型目录");
    eprintln!("[e2e] 目录模型（{} 个）= {}", ids.len(), ids.join(", "));
    assert!(!ids.is_empty(), "目录为空，无法选模型");

    let started = buddy2api_start(None).await.expect("启动 2API");
    assert_eq!(
        started.phase, "running",
        "启动失败：{:?}",
        started.last_error
    );
    assert!(!started.token.is_empty(), "必须生成入站访问令牌");
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;

    let mut headers = reqwest::header::HeaderMap::new();
    headers.insert(
        reqwest::header::AUTHORIZATION,
        format!("Bearer {}", started.token).parse().expect("令牌头"),
    );
    let client = reqwest::Client::builder()
        .default_headers(headers)
        .build()
        .expect("构造客户端");
    let base = format!("http://127.0.0.1:{}", started.port);

    // /v1/models：客户端靠它枚举模型
    let models = client
        .get(format!("{base}/v1/models"))
        .timeout(std::time::Duration::from_secs(60))
        .send()
        .await
        .expect("/v1/models 请求失败");
    let models_status = models.status();
    let models_json: serde_json::Value = models.json().await.unwrap_or(serde_json::Value::Null);
    let listed: Vec<String> = models_json["data"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|m| m.get("id").and_then(|x| x.as_str()).map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    eprintln!(
        "[e2e] /v1/models HTTP {} 共 {} 个：{}",
        models_status.as_u16(),
        listed.len(),
        listed.join(", ")
    );
    assert_eq!(models_status.as_u16(), 200, "/v1/models 非 200");

    // 逐个试模型，直到有一个真能出内容（免费账号常常只放开一部分）
    let mut succeeded = false;
    for model in ids.iter().take(8) {
        let resp = client
            .post(format!("{base}/v1/chat/completions"))
            .json(&serde_json::json!({
                "model": model,
                "messages": [{"role": "user", "content": "只回答数字：1+1=?"}],
                "stream": true
            }))
            .timeout(std::time::Duration::from_secs(90))
            .send()
            .await;
        let resp = match resp {
            Ok(r) => r,
            Err(e) => {
                eprintln!("[e2e] {model} 请求失败：{e}");
                continue;
            }
        };
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        let preview: String = text.chars().take(200).collect();
        eprintln!("[e2e] {model} -> HTTP {} body={preview}", status.as_u16());
        if status.as_u16() == 200 && text.contains("data:") {
            // D25：同协议也注入 stream_options.include_usage —— 末帧应带 usage。
            let usage_frame = text
                .lines()
                .filter(|line| line.starts_with("data:"))
                .filter_map(|line| serde_json::from_str::<serde_json::Value>(&line[5..]).ok())
                .find_map(|v| v.get("usage").cloned());
            eprintln!(
                "[e2e] {model} 末帧 usage = {}",
                usage_frame
                    .as_ref()
                    .map(|u| u.to_string())
                    .unwrap_or_else(|| "（上游没给 usage）".to_string())
            );
            succeeded = true;
            break;
        }
    }
    assert!(succeeded, "目录里的模型都没能成功出流（见上面日志）");

    buddy2api_stop().expect("停止 2API");
}
