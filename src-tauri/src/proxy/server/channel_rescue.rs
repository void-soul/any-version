//! 渠道校验兜底（⑦-0 换路径 + ⑦-0b 请求级抢救，D2 / D22）。
//!
//! 从 `dispatch.rs` 抽出来的原因：那段逻辑本身有 150 多行，塞在统一管线里既难读
//! 也让 `dispatch.rs` 越过行数基线。这里只做「发一次兜底请求 → 报告结果」，
//! 成功/失败的响应处理仍由调用方（`process_response` / 后续整流与协议回退）决定。
//!
//! 两条兜底的共同纪律：**只换通道，不改内容**。
//! - 换路径：只换 URL，body 与认证一律不动（实测校验对象是 URL + 会话头族，
//!   往 body 塞 conversationId 无效）；
//! - 请求级抢救：把 system/developer 文本搬进首条 user 消息、system 换中性提示词，
//!   文本一字不改（`proxy::move_system_to_user`）。

use super::{
    build_upstream_request, log_proxy, push_request_log, upstream_error, HeaderMap, Instant,
    SessionIds, StatusCode, UpstreamErrorKind, Value,
};
use crate::proxy::move_system_to_user::move_system_to_user;
use crate::proxy::types::UpstreamHeader;

/// 一次兜底尝试的结果。
pub(super) enum Rescue {
    /// 兜底成功：把这份上游响应交给 `process_response`。
    Rescued(reqwest::Response),
    /// 兜底发出去了但仍失败：带回新的错误状态/报文/类别，外层继续走整流/协议回退。
    Failed {
        status: StatusCode,
        error_body: String,
        kind: UpstreamErrorKind,
    },
    /// 没发出去（未配 alt base / URL 相同 / 网络失败）：外层保持原错误不变。
    Skipped,
}

/// 兜底所需的上文（全部只读）。
pub(super) struct RescueInput<'a> {
    pub client: &'a reqwest::Client,
    pub headers: &'a HeaderMap,
    pub outbound: &'a str,
    pub actual_model: &'a str,
    pub upstream_stream: bool,
    /// 首选路径的 URL（与 alt 相同时不重发，避免打两次同一个地址）。
    pub upstream_url: &'a str,
    /// 渠道校验的备用 base（`ProxyConfig::channel_check_alt_base_url`）。
    pub alt_base: Option<&'a str>,
    pub route_api_key: &'a str,
    pub route_headers: &'a [UpstreamHeader],
    pub out_body: &'a Value,
    pub session: Option<&'a SessionIds>,
    pub log_source: &'a str,
    pub started: Instant,
}

/// 换路径重发；两条路径都被渠道校验拒时再做一次请求级抢救。
///
/// 失败一律**不新增硬失败点**：返回 `Failed`/`Skipped` 让外层按原流程继续。
pub(super) async fn try_channel_rescue(input: RescueInput<'_>) -> Rescue {
    let Some(alt) = input.alt_base.map(str::trim).filter(|s| !s.is_empty()) else {
        return Rescue::Skipped;
    };
    let (alt_url, alt_auth) = crate::proxy::upstream::resolve_url(
        input.outbound,
        alt,
        input.actual_model,
        input.upstream_stream,
        Some(false),
    );
    if alt_url.is_empty() || alt_url == input.upstream_url {
        return Rescue::Skipped;
    }

    log_proxy(&format!(
        "↻ 渠道校验 → 换路径: POST {} auth={}",
        alt_url, alt_auth
    ));
    push_request_log(
        input.log_source,
        format!("↻ 渠道校验命中，换路径重试 {alt_url}"),
    );
    let alt_req = build_upstream_request(
        input.client,
        input.headers,
        &alt_url,
        alt_auth,
        input.route_api_key,
        input.route_headers,
        input.out_body,
        input.session,
    );
    match alt_req.send().await {
        Ok(alt_resp) if alt_resp.status().is_success() => {
            log_proxy(&format!(
                "✓ 换路径成功  ({}ms)",
                input.started.elapsed().as_millis()
            ));
            push_request_log(input.log_source, "✓ 渠道校验兜底成功".to_string());
            Rescue::Rescued(alt_resp)
        }
        Ok(alt_resp) => {
            let status = alt_resp.status();
            let error_body = alt_resp.text().await.unwrap_or_else(|e| {
                log_proxy(&format!("✗ 读取回退上游错误响应体失败: {e}"));
                format!("{{\"error\":{{\"message\":\"fallback error body unreadable: {e}\"}}}}")
            });
            let mut kind = upstream_error::classify(status.as_u16(), &error_body);
            // 回退路径上的 11102 只说明「这条路没这个模型」，不是模型真不存在：
            // 既不能对外宣称模型不可用，也不值得再整流/再回退。
            if kind == UpstreamErrorKind::ModelMissing {
                kind = UpstreamErrorKind::FallbackModelMissing;
            }
            let err_label = upstream_error::label(kind, status.as_u16(), &error_body);
            log_proxy(&format!(
                "✗ 换路径也失败: {} [{}]",
                status.as_u16(),
                err_label
            ));
            push_request_log(
                input.log_source,
                format!("✗ 换路径失败 {} {}", status.as_u16(), err_label),
            );

            // ⑦-0b 两条路径都被渠道校验拒 → **请求级抢救**（D22）：同一段文本换承载通道
            // 后上游就放行。抢救失败就按原错误继续走下面的流程。
            if kind == UpstreamErrorKind::ChannelCheck {
                if let Some(salvaged) = move_system_to_user(input.out_body) {
                    log_proxy("↻ 渠道校验双拒 → 搬运 system 到 user 后重试");
                    push_request_log(
                        input.log_source,
                        "↻ 渠道校验两条路径都被拒，搬运 system 文本后重试".to_string(),
                    );
                    let salvage_req = build_upstream_request(
                        input.client,
                        input.headers,
                        &alt_url,
                        alt_auth,
                        input.route_api_key,
                        input.route_headers,
                        &salvaged,
                        input.session,
                    );
                    match salvage_req.send().await {
                        Ok(salvage_resp) if salvage_resp.status().is_success() => {
                            log_proxy(&format!(
                                "✓ 抢救成功  ({}ms)",
                                input.started.elapsed().as_millis()
                            ));
                            push_request_log(input.log_source, "✓ 渠道校验抢救成功".to_string());
                            return Rescue::Rescued(salvage_resp);
                        }
                        Ok(salvage_resp) => {
                            let status = salvage_resp.status();
                            let error_body = salvage_resp.text().await.unwrap_or_default();
                            let kind = upstream_error::classify(status.as_u16(), &error_body);
                            let err_label =
                                upstream_error::label(kind, status.as_u16(), &error_body);
                            log_proxy(&format!(
                                "✗ 抢救也失败: {} [{}]",
                                status.as_u16(),
                                err_label
                            ));
                            return Rescue::Failed {
                                status,
                                error_body,
                                kind,
                            };
                        }
                        Err(e) => {
                            log_proxy(&format!("✗ 抢救请求失败: {e}"));
                        }
                    }
                }
            }
            Rescue::Failed {
                status,
                error_body,
                kind,
            }
        }
        Err(e) => {
            log_proxy(&format!("✗ 换路径请求失败: {e}"));
            push_request_log(input.log_source, format!("✗ 换路径请求失败: {e}"));
            Rescue::Skipped
        }
    }
}

/// 原路重发一次所需的上文（⑦-0c 用）。
pub(super) struct PlainRetry<'a> {
    pub client: &'a reqwest::Client,
    pub headers: &'a HeaderMap,
    pub url: &'a str,
    pub auth_name: &'a str,
    pub route_api_key: &'a str,
    pub route_headers: &'a [UpstreamHeader],
    pub body: &'a Value,
    pub session: Option<&'a SessionIds>,
    pub log_source: &'a str,
}

/// 去掉我们注入的 `stream_options` 后按原 URL 重发一次；2xx 才返回响应。
///
/// 只在错误报文点名该字段时由调用方触发（`proxy::stream_options::is_stream_options_rejected`）。
/// 不兜这一手的话，「同协议也注入 include_usage」反而把原本能通的请求变成 400。
pub(super) async fn retry_without_stream_options(
    input: PlainRetry<'_>,
) -> Option<reqwest::Response> {
    let mut stripped = input.body.clone();
    if let Some(o) = stripped.as_object_mut() {
        o.remove("stream_options");
    }
    log_proxy("↻ 上游不认 stream_options → 去掉后重试一次");
    push_request_log(
        input.log_source,
        "↻ 上游不认 stream_options，去掉后重试".to_string(),
    );
    let req = build_upstream_request(
        input.client,
        input.headers,
        input.url,
        input.auth_name,
        input.route_api_key,
        input.route_headers,
        &stripped,
        input.session,
    );
    match req.send().await {
        Ok(resp) if resp.status().is_success() => Some(resp),
        _ => None,
    }
}
