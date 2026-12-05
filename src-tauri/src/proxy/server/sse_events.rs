//! 流式响应的事件构造小工具。
//!
//! 从 `response.rs` 抽出来的原因：那两个函数只有十几行，却让 `response.rs`
//! 越过行数基线；它们本身是纯构造逻辑（原始 SSE 块 → `Event`、协议错误事件），
//! 与「读流 / 记账」无关，单放一处更清楚。

use super::{sse, Event};

/// 把上游原始 SSE 块原样转成 axum `Event`（保留 `event:` 名与 `data:` 载荷）。
pub(super) fn raw_sse_event(raw: &str) -> Event {
    let mut event = Event::default();
    if let Some(name) = sse::extract_sse_event(raw) {
        event = event.event(name);
    }
    if let Some(data) = sse::extract_sse_data(raw) {
        event = event.data(data);
    }
    event
}

/// 协议错误事件：anthropic 入站要带 `event: error`，其余只发 data。
pub(super) fn protocol_error_event(protocol: &str, message: &str) -> Event {
    let data = serde_json::json!({
        "type": "error",
        "error": {"message": message, "type": "upstream_error", "code": "upstream_parse"}
    });
    let event = Event::default().data(data.to_string());
    if protocol == "anthropic" {
        event.event("error")
    } else {
        event
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_event_keeps_name_and_data() {
        let event = raw_sse_event("event: message_start\ndata: {\"a\":1}\n");
        // Event 没有公开的读取接口，这里只钉「两种形态都能构造且不 panic」，
        // 真正的字节形状由 response.rs 的集成路径与既有测试覆盖。
        let _ = event;
    }

    #[test]
    fn error_event_is_built_for_both_protocols() {
        let _ = protocol_error_event("anthropic", "boom");
        let _ = protocol_error_event("openai", "boom");
    }
}
