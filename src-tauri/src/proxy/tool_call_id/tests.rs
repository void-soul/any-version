use super::*;
use bytes::Bytes;
use futures_util::StreamExt;
use serde_json::{json, Value};

async fn run_stream(raw: &str) -> String {
    let chunks: Vec<Result<Bytes, std::io::Error>> = raw
        .as_bytes()
        .chunks(1)
        .map(|c| Ok(Bytes::copy_from_slice(c)))
        .collect();
    let stream = normalize_openai_stream(futures_util::stream::iter(chunks), true);
    let out: Vec<Bytes> = stream
        .map(|item| item.expect("stream item"))
        .collect()
        .await;
    let mut bytes = Vec::new();
    for chunk in out {
        bytes.extend_from_slice(&chunk);
    }
    String::from_utf8(bytes).expect("utf8")
}

fn data_frames(text: &str) -> Vec<Value> {
    text.split("\n\n")
        .filter_map(|block| {
            let data = crate::proxy::sse::extract_sse_data(block)?;
            if data == "[DONE]" {
                None
            } else {
                serde_json::from_str::<Value>(&data).ok()
            }
        })
        .collect()
}

#[tokio::test]
async fn stream_keeps_first_tool_call_id() {
    let raw = "data: {\"choices\":[{\"index\":0,\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"call_real\",\"function\":{\"name\":\"lookup\",\"arguments\":\"{\"}}]}}]}\n\n\
data: {\"choices\":[{\"index\":0,\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"\",\"function\":{\"arguments\":\"}\"}}]},\"finish_reason\":\"tool_calls\"}]}\n\n\
data: [DONE]\n\n";
    let frames = data_frames(&run_stream(raw).await);
    assert!(frames.len() >= 2, "frames={frames:?}");
    let first = &frames[0]["choices"][0]["delta"]["tool_calls"][0];
    assert_eq!(first["id"], json!("call_real"));
    assert_eq!(first["type"], json!("function"));
    let second = &frames[1]["choices"][0]["delta"]["tool_calls"][0];
    assert!(
        second.get("id").is_none(),
        "后续分片应删除 id 字段: {second}"
    );
}

#[tokio::test]
async fn stream_fills_blank_first_id_and_late_name() {
    let raw = "data: {\"choices\":[{\"index\":0,\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"   \",\"function\":{\"arguments\":\"{\"}}]}}]}\n\n\
data: {\"choices\":[{\"index\":0,\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"\",\"function\":{\"name\":\"lookup\",\"arguments\":\"}\"}}]},\"finish_reason\":\"tool_calls\"}]}\n\n\
data: [DONE]\n\n";
    let frames = data_frames(&run_stream(raw).await);
    let first = &frames[0]["choices"][0]["delta"]["tool_calls"][0];
    let id = first["id"].as_str().unwrap_or("");
    assert!(
        id.starts_with("call_wb_") && id.len() > "call_wb_".len(),
        "空白首片 id 应补成 call_wb_xxx，got {id:?}"
    );
    assert_eq!(first["type"], json!("function"));
    let second = &frames[1]["choices"][0]["delta"]["tool_calls"][0];
    assert_eq!(second["function"]["name"], json!("lookup"));
    assert!(second.get("id").is_none(), "{second}");
}

#[tokio::test]
async fn stream_preserves_untouched_bytes() {
    let raw = "\u{feff}: ping\r\n\r\ndata: {\"choices\":[{\"delta\":{\"content\":\"hi\"}}]}\r\n\r\n\
data: {\"choices\":[{\"index\":0,\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"call_ok\",\"type\":\"function\",\"function\":{\"name\":\"f\",\"arguments\":\"{}\"}}]}}]}\n\n\
data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n";
    assert_eq!(run_stream(raw).await, raw);
}

#[test]
fn aggregate_fills_missing_tool_call_id() {
    let chunks = vec![
        json!({"choices":[{"index":0,"delta":{"tool_calls":[
            {"index":0,"id":"","function":{"name":"lookup","arguments":"{"}}]}}]}),
        json!({"choices":[{"index":0,"delta":{"tool_calls":[
            {"index":0,"id":"","function":{"arguments":"}"}}]}}]}),
        json!({"choices":[{"index":0,"delta":{},"finish_reason":"tool_calls"}]}),
    ];
    let out = crate::proxy::sse::aggregate_chat_chunks(&chunks, "m");
    let calls = out["choices"][0]["message"]["tool_calls"]
        .as_array()
        .unwrap();
    assert_eq!(calls.len(), 1);
    let id = calls[0]["id"].as_str().unwrap_or("");
    assert!(
        id.starts_with("call_wb_"),
        "aggregate 应收尾补齐空 id，got {id:?}"
    );
    assert_eq!(calls[0]["type"], json!("function"));
    assert_eq!(calls[0]["function"]["arguments"], json!("{}"));
}

#[test]
fn aggregate_keeps_first_non_blank_id_and_name() {
    let chunks = vec![
        json!({"choices":[{"delta":{"tool_calls":[
            {"index":0,"id":"call_a","function":{"name":"lookup","arguments":"{"}}]}}]}),
        json!({"choices":[{"delta":{"tool_calls":[
            {"index":0,"id":"   ","function":{"name":"evil","arguments":"}"}}]}}]}),
        json!({"choices":[{"delta":{"tool_calls":[
            {"index":0,"id":"call_b","function":{"name":"other","arguments":""}}]}}]}),
    ];
    let out = crate::proxy::sse::aggregate_chat_chunks(&chunks, "m");
    let calls = out["choices"][0]["message"]["tool_calls"]
        .as_array()
        .unwrap();
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert_eq!(calls[0]["id"], json!("call_a"));
    assert_eq!(calls[0]["function"]["name"], json!("lookup"));
    assert_eq!(calls[0]["function"]["arguments"], json!("{}"));
}

#[test]
fn aggregate_allows_late_name_when_first_fragment_had_none() {
    let chunks = vec![
        json!({"choices":[{"delta":{"tool_calls":[
            {"index":0,"id":"call_x","function":{"arguments":"{"}}]}}]}),
        json!({"choices":[{"delta":{"tool_calls":[
            {"index":0,"id":"","function":{"name":"lookup","arguments":"}"}}]}}]}),
    ];
    let out = crate::proxy::sse::aggregate_chat_chunks(&chunks, "m");
    let call = &out["choices"][0]["message"]["tool_calls"][0];
    assert_eq!(call["id"], json!("call_x"));
    assert_eq!(call["function"]["name"], json!("lookup"));
    assert_eq!(call["function"]["arguments"], json!("{}"));
}

#[test]
fn resolve_tool_call_id_trims_and_generates() {
    assert_eq!(resolve_tool_call_id("  call_1  "), "call_1");
    assert!(resolve_tool_call_id("").starts_with("call_wb_"));
    assert!(resolve_tool_call_id("   ").starts_with("call_wb_"));
}
