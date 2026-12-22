//! 2API 风控闸门 / 结果上报 / 失败提示的适配层。
//!
//! 从 `dispatch.rs` 抽出来：统一管线已接近行数上限（AUDIT-049），且这部分逻辑
//! 只是把协议层事件转给 `proxy::hooks`（应用层决定是否暂停），不承载协议转换语义。

use axum::response::IntoResponse;

use super::super::{
    json, log_proxy, process_response, push_request_log, Json, ProxyConfig, ProxyState, Response,
    StatusCode, UpstreamErrorKind,
};

/// 应用层熔断闸门命中时的 503 响应。
pub(super) async fn paused_response(
    state: &ProxyState,
    config: &ProxyConfig,
    reason: String,
) -> Response {
    state.stats.write().await.failed_requests += 1;
    log_proxy(&format!("✗ 熔断暂停中，拒绝请求: {reason}"));
    push_request_log(&config.source, format!("✗ 已暂停：{reason}"));
    (
        StatusCode::SERVICE_UNAVAILABLE,
        Json(json!({
            "error": {
                "message": reason,
                "type": "risk_paused",
                "code": "2api_paused",
            }
        })),
    )
        .into_response()
}

/// 转发上游成功响应，并把「上游成功」上报给应用层熔断器。
pub(super) async fn respond(
    state: &ProxyState,
    upstream_resp: reqwest::Response,
    config: &ProxyConfig,
    inbound: &str,
    outbound: &str,
    claimed_model: &str,
    actual_model: &str,
    is_stream: bool,
    upstream_stream: bool,
) -> Response {
    let response = process_response(
        state,
        upstream_resp,
        config,
        inbound,
        outbound,
        claimed_model,
        actual_model,
        is_stream,
        upstream_stream,
    )
    .await;
    if response.status().is_success() {
        crate::proxy::hooks::current().record_upstream_outcome(&config.tool_id, true, None);
    }
    response
}

/// 最终失败响应体：保留既有 `上游返回错误 (status): body` 前缀，再追加应用层提示。
pub(super) fn error_message(
    config: &ProxyConfig,
    kind: UpstreamErrorKind,
    status: StatusCode,
    error_body: &str,
) -> String {
    let base = format!("上游返回错误 ({}): {}", status, error_body);
    match crate::proxy::hooks::current().failure_hint(&config.tool_id, kind.as_str()) {
        Some(hint) => format!("{base}\n{hint}"),
        None => base,
    }
}
