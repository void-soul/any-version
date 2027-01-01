//! 流式用量：OpenAI 出站补 `stream_options.include_usage`（对齐参考 2c2f416）。
//!
//! OpenAI 形态的上游在流式下**默认不吐 usage**，只有请求里带
//! `stream_options.include_usage` 才会在末帧补一块。我们此前只在跨协议转换
//! （`transform::anthropic_to_openai`）里注入，**同协议透传**（`convert_request`
//! 的 `a == b` 分支直接 `body.clone()`）漏了 —— 于是 openai→openai 的流式请求
//! 用量面板只能记 0。
//!
//! 注入必须有退路：个别网关不认这个字段会直接 400/422。参考侧的做法是「注入，
//! 被拒就去掉重试一次」（我们 `proxy/channel/stream.rs` 已是同一套），
//! [`is_stream_options_rejected`] 供代理侧做这个判定。

use serde_json::{json, Value};

/// 出站 OpenAI 流式请求补上 `stream_options.include_usage`。
///
/// 调用方已显式配置 `stream_options` 时**不动**（工具/用户的显式意图优先）。
/// 返回是否真的改动了请求体。
pub fn ensure_openai_stream_usage(body: &mut Value) -> bool {
    let Some(obj) = body.as_object_mut() else {
        return false;
    };
    if obj.contains_key("stream_options") {
        return false;
    }
    obj.insert("stream_options".into(), json!({ "include_usage": true }));
    true
}

/// 上游是否因为 `stream_options` / `include_usage` 拒绝请求。
///
/// 只认 400/422：其它状态码（401/404/429/5xx）与这个字段无关，
/// 去掉字段重发只会多打一次上游。
pub fn is_stream_options_rejected(status: u16, error_body: &str) -> bool {
    if status != 400 && status != 422 {
        return false;
    }
    let lower = error_body.to_lowercase();
    lower.contains("stream_options") || lower.contains("include_usage")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn injects_when_absent() {
        let mut body = json!({"model": "hy3", "stream": true});
        assert!(ensure_openai_stream_usage(&mut body));
        assert_eq!(body["stream_options"]["include_usage"], json!(true));
    }

    #[test]
    fn never_overwrites_explicit_configuration() {
        // 工具显式关掉 usage 时不能偷偷打开
        let mut body = json!({"stream": true, "stream_options": {"include_usage": false}});
        assert!(!ensure_openai_stream_usage(&mut body));
        assert_eq!(body["stream_options"]["include_usage"], json!(false));
        // 显式配了别的子字段同样不动
        let mut other = json!({"stream_options": {"other": 1}});
        assert!(!ensure_openai_stream_usage(&mut other));
        assert_eq!(other["stream_options"], json!({"other": 1}));
    }

    #[test]
    fn non_object_body_is_left_alone() {
        let mut body = json!("not an object");
        assert!(!ensure_openai_stream_usage(&mut body));
        assert_eq!(body, json!("not an object"));
    }

    #[test]
    fn rejection_detection_is_status_and_field_scoped() {
        assert!(is_stream_options_rejected(
            400,
            "{\"error\":{\"message\":\"Unknown parameter: 'stream_options'\"}}"
        ));
        assert!(is_stream_options_rejected(
            422,
            "include_usage is not supported"
        ));
        // 字段无关的 400 不算（去掉字段重发只是多打一次上游）
        assert!(!is_stream_options_rejected(
            400,
            "{\"error\":{\"message\":\"bad model\"}}"
        ));
        // 其它状态码一律不算
        assert!(!is_stream_options_rejected(401, "stream_options"));
        assert!(!is_stream_options_rejected(500, "stream_options"));
    }
}
