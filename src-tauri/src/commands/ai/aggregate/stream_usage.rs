//! 聚合层流式用量：`stream_options` 的兜底判定（纯逻辑，便于单测）。
//!
//! 注入在 `upstream_response.rs`（OpenAI 出站 + 同协议流式，补 `stream_options.include_usage`），
//! 兜底在 `forward.rs`：上游 400/422 点名该字段时**去掉重发一次**。
//!
//! 判定复用 `proxy::stream_options::is_stream_options_rejected`，与代理侧同一套口径 ——
//! 注入协议字段必须配「被拒就撤回」的退路，否则对齐动作本身会把能通的请求变成 400。

use serde_json::Value;

/// 上游因 `stream_options` 拒绝时的兜底请求体：去掉该字段后重发一次。
///
/// 只在「400/422 且报文点名 `stream_options` / `include_usage`」**且**本次出站体确实带了
/// 这个字段时返回 `Some`；其余一律 `None` —— 去掉字段重发只会多打一次上游。
pub(super) fn strip_stream_options_for_retry(
    status: Option<u16>,
    error_body: &str,
    outbound_body: &Value,
) -> Option<Value> {
    let status = status?;
    if outbound_body.get("stream_options").is_none() {
        return None;
    }
    if !crate::proxy::stream_options::is_stream_options_rejected(status, error_body) {
        return None;
    }
    let mut fixed = outbound_body.clone();
    fixed.as_object_mut()?.remove("stream_options");
    Some(fixed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn strips_field_when_upstream_names_it() {
        let sent = json!({
            "model": "m",
            "stream": true,
            "stream_options": { "include_usage": true }
        });
        let fixed = strip_stream_options_for_retry(
            Some(400),
            "{\"error\":{\"message\":\"Unknown parameter: 'stream_options'\"}}",
            &sent,
        )
        .expect("点名该字段的 400 应触发兜底");
        assert!(fixed.get("stream_options").is_none(), "{fixed}");
        // 其余字段必须原样保留（兜底只撤这一个字段）
        assert_eq!(fixed["model"], json!("m"));
        assert_eq!(fixed["stream"], json!(true));
    }

    #[test]
    fn strips_on_422_include_usage() {
        let sent = json!({ "stream": true, "stream_options": { "include_usage": true } });
        let fixed = strip_stream_options_for_retry(
            Some(422),
            "include_usage is not supported",
            &sent,
        )
        .expect("422 点名 include_usage 应触发兜底");
        assert!(fixed.get("stream_options").is_none(), "{fixed}");
    }

    #[test]
    fn keeps_body_when_error_is_unrelated() {
        // 字段无关的 400：去掉重发只会多打一次上游
        let sent = json!({ "stream": true, "stream_options": { "include_usage": true } });
        assert!(strip_stream_options_for_retry(
            Some(400),
            "{\"error\":{\"message\":\"bad model\"}}",
            &sent
        )
        .is_none());
    }

    #[test]
    fn no_retry_when_field_was_never_sent() {
        let sent = json!({ "model": "m", "stream": true });
        assert!(strip_stream_options_for_retry(
            Some(400),
            "Unknown parameter: 'stream_options'",
            &sent
        )
        .is_none());
    }

    #[test]
    fn no_retry_for_other_statuses_or_missing_status() {
        let sent = json!({ "stream": true, "stream_options": { "include_usage": true } });
        for status in [Some(401u16), Some(429), Some(500), None] {
            assert!(
                strip_stream_options_for_retry(status, "stream_options", &sent).is_none(),
                "状态 {status:?} 不该触发兜底"
            );
        }
    }

    #[test]
    fn non_object_body_never_retries() {
        // 出站体不是对象时没有可删的字段，直接放弃兜底
        assert!(strip_stream_options_for_retry(Some(400), "stream_options", &json!("x")).is_none());
    }
}
