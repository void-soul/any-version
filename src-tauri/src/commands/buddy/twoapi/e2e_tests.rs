use super::*;

/// 端到端：真机起服务、打真请求。
///
/// 单元测试证明不了代理链路（proxy 转换 → 上游 → SSE）真的通。
/// 需要网络与本机 WorkBuddy，默认不跑：
/// `cargo test --no-default-features --lib -- --ignored twoapi::e2e`
#[tokio::test]
#[ignore = "端到端：需要网络与本机 WorkBuddy"]
async fn e2e_chat_completions_against_real_backend() {
    let started = buddy2api_start(None).await.expect("启动 2API");
    assert_eq!(
        started.phase, "running",
        "启动失败：{:?}",
        started.last_error
    );
    assert!(!started.token.is_empty(), "启动后必须生成入站访问令牌");

    // axum 监听是异步的，给它一点时间
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;

    let client = reqwest::Client::new();
    let url = format!("http://127.0.0.1:{}/v1/chat/completions", started.port);
    let payload = serde_json::json!({
        "model": "hy3",
        "messages": [{"role": "user", "content": "1+1=? 只回答数字"}],
        "stream": false
    });
    let resp = client
        .post(&url)
        .bearer_auth(&started.token)
        .json(&payload)
        .timeout(std::time::Duration::from_secs(90))
        .send()
        .await
        .expect("请求失败");
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    println!("[e2e] 非流式 HTTP {status}");
    assert_eq!(status.as_u16(), 200, "非流式失败：{body}");
    let v: serde_json::Value = serde_json::from_str(&body).expect("响应不是 JSON");
    let content = v["choices"][0]["message"]["content"].as_str().unwrap_or("");
    println!("[e2e] content = {content:?}");
    assert!(!content.is_empty(), "内容为空：{body}");

    buddy2api_stop().expect("停止 2API");
}

/// 端到端：流式 + Anthropic messages + /v1/models
#[tokio::test]
#[ignore = "端到端：需要网络与本机 WorkBuddy"]
async fn e2e_streaming_anthropic_and_models() {
    let started = buddy2api_start(None).await.expect("启动 2API");
    assert_eq!(
        started.phase, "running",
        "启动失败：{:?}",
        started.last_error
    );
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    let client = reqwest::Client::new();
    let base = format!("http://127.0.0.1:{}", started.port);

    // 流式
    let resp = client
        .post(format!("{base}/v1/chat/completions"))
        .bearer_auth(&started.token)
        .json(&serde_json::json!({
            "model": "hy3",
            "messages": [{"role": "user", "content": "说：好"}],
            "stream": true
        }))
        .timeout(std::time::Duration::from_secs(90))
        .send()
        .await
        .expect("流式请求失败");
    let st = resp.status();
    let text = resp.text().await.unwrap_or_default();
    println!(
        "[e2e] 流式 HTTP {st}，body 前 120 字 = {:?}",
        &text[..std::cmp::min(120, text.len())]
    );
    assert_eq!(st.as_u16(), 200, "流式失败：{text}");
    assert!(text.contains("data:"), "应是 SSE 格式：{text}");

    // Anthropic messages
    let resp2 = client
        .post(format!("{base}/v1/messages"))
        .bearer_auth(&started.token)
        .json(&serde_json::json!({
            "model": "hy3",
            "max_tokens": 64,
            "messages": [{"role": "user", "content": "1+1=?"}]
        }))
        .timeout(std::time::Duration::from_secs(90))
        .send()
        .await
        .expect("messages 请求失败");
    let st2 = resp2.status();
    let text2 = resp2.text().await.unwrap_or_default();
    println!(
        "[e2e] messages HTTP {st2}，body 前 160 字 = {:?}",
        &text2.chars().take(160).collect::<String>()
    );
    assert_eq!(st2.as_u16(), 200, "messages 失败：{text2}");

    // /v1/models —— 客户端靠它枚举模型
    let resp3 = client
        .get(format!("{base}/v1/models"))
        .bearer_auth(&started.token)
        .timeout(std::time::Duration::from_secs(60))
        .send()
        .await
        .expect("models 请求失败");
    let st3 = resp3.status();
    let text3 = resp3.text().await.unwrap_or_default();
    println!(
        "[e2e] models HTTP {st3}，body 前 200 字 = {:?}",
        &text3.chars().take(200).collect::<String>()
    );

    buddy2api_stop().expect("停止 2API");
}

/// 端到端：/v1/models 必须列全（客户端靠它枚举模型，含 space-bunny 这类新模型）
#[tokio::test]
#[ignore = "端到端：需要网络与本机 WorkBuddy"]
async fn e2e_models_lists_new_models() {
    let started = buddy2api_start(None).await.expect("启动 2API");
    assert_eq!(started.phase, "running");
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    let client = reqwest::Client::new();
    // 无令牌必须被拒（本机其它进程不能白嫖账号额度）
    let unauthorized = client
        .get(format!("http://127.0.0.1:{}/v1/models", started.port))
        .timeout(std::time::Duration::from_secs(60))
        .send()
        .await
        .expect("无令牌请求失败");
    assert_eq!(unauthorized.status().as_u16(), 401, "无令牌访问应返回 401");
    let resp = client
        .get(format!("http://127.0.0.1:{}/v1/models", started.port))
        .bearer_auth(&started.token)
        .timeout(std::time::Duration::from_secs(60))
        .send()
        .await
        .expect("models 请求失败");
    assert_eq!(resp.status().as_u16(), 200);
    let v: serde_json::Value = resp.json().await.expect("不是 JSON");
    let ids: Vec<String> = v["data"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|m| m.get("id").and_then(|x| x.as_str()).map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    println!("[e2e] /v1/models 共 {} 个", ids.len());
    println!("[e2e] 列表 = {}", ids.join(", "));
    assert!(
        ids.iter().any(|i| i == "space-bunny"),
        "必须含 space-bunny（上游已支持、本地 product.json 没有的模型）"
    );
    buddy2api_stop().expect("停止 2API");
}

#[cfg(test)]
mod direct_probe {
    use super::*;

    /// 二分定位：绕开 proxy 直连上游。若这里 200 而经 proxy 404，问题在转发；
    /// 若这里也 404，问题在凭据或上游。
    #[tokio::test]
    #[ignore = "诊断用：需要网络与本机 WorkBuddy"]
    async fn probe_upstream_directly() {
        let creds = credentials_instance().expect("凭据");
        let acct = creds.current().expect("当前账号");
        eprintln!(
            "[direct] uid={} domain={} token_len={}",
            acct.uid,
            acct.domain,
            acct.access_token.len()
        );
        use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
        let mut headers = HeaderMap::new();
        for h in workbuddy_headers(&acct) {
            let n: HeaderName = h.key.parse().unwrap();
            let v: HeaderValue = h.value.parse().unwrap();
            headers.insert(n, v);
        }
        for path in ["/v2/chat/completions", "/v2/models"] {
            let method = if path.contains("chat") { "POST" } else { "GET" };
            let mut req = reqwest::Client::new()
                .request(
                    reqwest::Method::from_bytes(method.as_bytes()).unwrap(),
                    format!("{}{}", super::upstream::BACKEND_BASE, path),
                )
                .headers(headers.clone())
                .timeout(std::time::Duration::from_secs(30));
            if method == "POST" {
                req = req.json(&serde_json::json!({"model":"hy3","messages":[{"role":"user","content":"1+1=?"}],"stream":false}));
            }
            match req.send().await {
                Ok(r) => {
                    let s = r.status();
                    let t = r.text().await.unwrap_or_default();
                    eprintln!(
                        "[direct] {method} {path} -> {s}  {}",
                        &t[..std::cmp::min(160, t.len())]
                    );
                }
                Err(e) => eprintln!("[direct] {method} {path} 请求失败: {e}"),
            }
            // 上游可能只收流式：单独验证一次
            if method == "POST" {
                let stream_req = reqwest::Client::new()
                    .post(format!(
                        "{}/v2/chat/completions",
                        super::upstream::BACKEND_BASE
                    ))
                    .headers(headers.clone())
                    .timeout(std::time::Duration::from_secs(30))
                    .json(&serde_json::json!({
                        "model": "hy3",
                        "messages": [{"role": "user", "content": "1+1=?"}],
                        "stream": true
                    }));
                match stream_req.send().await {
                    Ok(r) => {
                        let s = r.status();
                        let t = r.text().await.unwrap_or_default();
                        eprintln!(
                            "[direct] POST /v2/chat/completions (stream=true) -> {s}  {}",
                            &t[..std::cmp::min(200, t.len())]
                        );
                    }
                    Err(e) => eprintln!("[direct] 流式请求失败: {e}"),
                }
            }
        }
    }
}
