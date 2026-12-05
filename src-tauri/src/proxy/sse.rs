//! SSE 流式解析工具

/// Network chunks are arbitrary byte fragments, never UTF-8 or SSE boundaries.
/// Decode only complete lines, retaining unfinished bytes between pushes.
#[derive(Default)]
pub struct SseBuffer {
    bytes: Vec<u8>,
    scan: usize,
    line_start: usize,
    block: String,
    skip_lf: bool,
    started: bool,
    failed: bool,
}

impl SseBuffer {
    pub fn push(&mut self, bytes: &[u8]) {
        if self.line_start > 0 {
            self.bytes.drain(..self.line_start);
            self.scan -= self.line_start;
            self.line_start = 0;
        }
        self.bytes.extend_from_slice(bytes);
    }

    pub fn next_block(&mut self) -> Result<Option<String>, &'static str> {
        if self.failed { return Err("invalid UTF-8 in upstream event stream"); }
        while self.scan < self.bytes.len() {
            let byte = self.bytes[self.scan];
            self.scan += 1;
            if self.skip_lf {
                self.skip_lf = false;
                if byte == b'\n' { self.line_start = self.scan; continue; }
            }
            if byte != b'\r' && byte != b'\n' { continue; }
            self.skip_lf = byte == b'\r';
            let line = match std::str::from_utf8(&self.bytes[self.line_start..self.scan - 1]) {
                Ok(line) => line.to_string(),
                Err(_) => { self.failed = true; return Err("invalid UTF-8 in upstream event stream"); }
            };
            self.line_start = self.scan;
            let line = self.strip_initial_bom(&line);
            if line.is_empty() {
                if !self.block.is_empty() { return Ok(Some(std::mem::take(&mut self.block))); }
            } else {
                if !self.block.is_empty() { self.block.push('\n'); }
                self.block.push_str(line);
            }
        }
        Ok(None)
    }

    fn strip_initial_bom<'a>(&mut self, line: &'a str) -> &'a str {
        if std::mem::replace(&mut self.started, true) { line }
        else { line.strip_prefix('\u{feff}').unwrap_or(line) }
    }

    /// Expose the final undelimited block for callers with legacy JSON-tail
    /// compatibility. The caller must validate it, not assume EOF is success.
    pub fn finish(&mut self) -> Result<Option<String>, &'static str> {
        if self.failed { return Err("invalid UTF-8 in upstream event stream"); }
        let line = std::str::from_utf8(&self.bytes[self.line_start..])
            .map_err(|_| "incomplete UTF-8 at end of upstream event stream")?.to_string();
        let line = self.strip_initial_bom(&line);
        if !line.is_empty() {
            if !self.block.is_empty() { self.block.push('\n'); }
            self.block.push_str(line);
        }
        self.bytes.clear(); self.scan = 0; self.line_start = 0;
        Ok((!self.block.is_empty()).then(|| std::mem::take(&mut self.block)))
    }
}

/// 从 SSE 块中提取 data 字段值
pub fn extract_sse_data(block: &str) -> Option<String> {
    let data: Vec<&str> = block.split(['\r', '\n']).filter_map(|line| {
        if line == "data" { Some("") }
        else { line.strip_prefix("data:").map(|value| value.strip_prefix(' ').unwrap_or(value)) }
    }).collect();
    (!data.is_empty()).then(|| data.join("\n"))
}

/// 从 SSE 块中提取 event 字段值
pub fn extract_sse_event(block: &str) -> Option<String> {
    for line in block.lines() {
        if let Some(rest) = line.strip_prefix("event:") {
            let event = rest.strip_prefix(" ").unwrap_or(rest);
            if !event.is_empty() {
                return Some(event.to_string());
            }
        }
    }
    None
}

#[cfg(test)]
#[path = "sse/parser_tests.rs"]
mod parser_tests;

/// 把 OpenAI `chat.completion.chunk` 序列聚合成单个 `chat.completion`。
///
/// 用于「上游只收流式」的场景（`ProxyConfig::force_upstream_stream`）：客户端要的是
/// 非流式响应，但上游拒绝非流式请求（如 WorkBuddy 后端返回
/// `Non-stream chat request is currently not supported`）。于是代理强制发流式、
/// 在本地收集聚合，再交回一个普通 JSON —— 客户端完全看不出中间发生了什么。
///
/// `fallback_model`：上游没给 `model` 时用它（我们请求时用的那个），
/// 别让客户端拿到空 model。
pub fn aggregate_chat_chunks(
    chunks: &[serde_json::Value],
    fallback_model: &str,
) -> serde_json::Value {
    use serde_json::{json, Value};

    let mut id: Option<String> = None;
    let mut model: Option<String> = None;
    let mut created: Option<i64> = None;
    let mut content = String::new();
    let mut reasoning = String::new();
    // 内联 think 标签剥离：DeepSeek/MiniMax 把 reasoning 内联进 content 开头，
    // 逐增量剥成 reasoning_content + content（抄 cc-switch #7741）。
    let mut think_splitter = crate::proxy::inline_think::InlineThinkSplitter::default();
    let mut finish_reason = Value::Null;
    let mut usage: Option<Value> = None;
    let mut role = String::from("assistant");
    // 工具调用：index → (id, type, name, arguments)
    //
    // **必须聚合**：这条路径（上游只收流式 → 代理聚合成非流式）原先只收 content 与
    // reasoning，工具调用被静默丢掉 —— 客户端看到的就是「模型说了段计划然后停住」，
    // 一次工具都不执行。两种来源都认：标准 `delta.tool_calls`（分段增量），
    // 以及少数上游在流中间用 `message.tool_calls` 一次给全。
    let mut tools: Vec<(u64, String, String, String, String)> = Vec::new();

    for chunk in chunks {
        if id.is_none() {
            id = chunk
                .get("id")
                .and_then(|v| v.as_str())
                .map(str::to_string);
        }
        if model.is_none() {
            model = chunk
                .get("model")
                .and_then(|v| v.as_str())
                .map(str::to_string);
        }
        if created.is_none() {
            created = chunk.get("created").and_then(|v| v.as_i64());
        }
        // usage 帧可能没有 choices，单独收
        if let Some(u) = chunk.get("usage") {
            if u.is_object() {
                usage = Some(u.clone());
            }
        }
        let Some(choices) = chunk.get("choices").and_then(|c| c.as_array()) else {
            continue;
        };
        let Some(first) = choices.first() else { continue };
        if let Some(r) = first
            .get("delta")
            .and_then(|d| d.get("role"))
            .and_then(|r| r.as_str())
        {
            if !r.is_empty() {
                role = r.to_string();
            }
        }
        if let Some(delta) = first.get("delta") {
            if let Some(c) = delta.get("content").and_then(|c| c.as_str()) {
                let (think, text) = think_splitter.push(c);
                if let Some(t) = think {
                    reasoning.push_str(&t);
                }
                if let Some(x) = text {
                    content.push_str(&x);
                }
            }
            // 思维链：混元等模型单独给这个字段，不聚合客户端就看不到推理内容
            for key in ["reasoning_content", "reasoning"] {
                if let Some(c) = delta.get(key).and_then(|c| c.as_str()) {
                    reasoning.push_str(c);
                    break;
                }
            }
            if let Some(calls) = delta.get("tool_calls").and_then(|c| c.as_array()) {
                for call in calls {
                    push_tool_call(&mut tools, call, true);
                }
            }
        }
        // 非标准但存在的写法：工具调用放在流中间的 message 里
        if let Some(calls) = first
            .get("message")
            .and_then(|m| m.get("tool_calls"))
            .and_then(|c| c.as_array())
        {
            for call in calls {
                push_tool_call(&mut tools, call, false);
            }
        }
        if let Some(fr) = first.get("finish_reason") {
            if !fr.is_null() {
                finish_reason = fr.clone();
            }
        }
    }

    // 冲刷内联 think 残留：未闭合的 think 块按思考、半截开标签按正文，保住已收到的载荷
    let (think, text) = think_splitter.flush();
    if let Some(t) = think {
        reasoning.push_str(&t);
    }
    if let Some(x) = text {
        content.push_str(&x);
    }

    let mut message = json!({ "role": role, "content": content });
    if !reasoning.is_empty() {
        message["reasoning_content"] = json!(reasoning);
    }
    if !tools.is_empty() {
        let calls: Vec<Value> = tools
            .iter()
            .map(|(_, id, kind, name, args)| {
                json!({
                    "id": id,
                    "type": kind,
                    "function": { "name": name, "arguments": args }
                })
            })
            .collect();
        message["tool_calls"] = json!(calls);
        // 上游没给 finish_reason 时补上：客户端（如 Codex）只认 tool_calls 才会去执行
        if finish_reason.is_null() {
            finish_reason = json!("tool_calls");
        }
    }
    let mut out = json!({
        "id": id.unwrap_or_else(|| "gen-aggregated".to_string()),
        "object": "chat.completion",
        "created": created.unwrap_or(0),
        "model": model.unwrap_or_else(|| fallback_model.to_string()),
        "choices": [{
            "index": 0,
            "message": message,
            "finish_reason": finish_reason
        }]
    });
    if let Some(u) = usage {
        out["usage"] = u;
    }
    out
}

/// 把一帧里的 tool_calls 条目并进聚合表。
///
/// `incremental = true`（标准 `delta.tool_calls`）时 `arguments` 是**增量片段**，要接在
/// 已有片段之后；`false`（`message.tool_calls` 一次给全）时直接覆盖。
///
/// **无 `index` 时按 `id` 归槽**（2026-12-05 修正，对齐参考 423d697）：
/// 原先 `unwrap_or(0)` 会把一条帧里的多个工具调用全部并进 0 号槽 ——
/// 客户端拿到的是「一个参数拼在一起、名字被覆盖」的畸形调用，执行的是错工具。
fn push_tool_call(
    tools: &mut Vec<(u64, String, String, String, String)>,
    call: &serde_json::Value,
    incremental: bool,
) {
    let id = call
        .get("id")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let index = match call.get("index").and_then(|v| v.as_u64()) {
        Some(index) => index,
        None => {
            // 无 index：优先按 id 找已有槽；id 也为空（纯增量帧）就新开一槽，
            // 绝不再默认并进 0 号槽。
            let existing = if id.is_empty() {
                None
            } else {
                tools.iter().position(|(_, slot_id, _, _, _)| *slot_id == id)
            };
            match existing {
                Some(position) => tools[position].0,
                None => tools.iter().map(|(slot, _, _, _, _)| *slot).max().map_or(0, |max| max + 1),
            }
        }
    };
    let kind = call
        .get("type")
        .and_then(|v| v.as_str())
        .unwrap_or("function")
        .to_string();
    let func = call.get("function");
    let name = func
        .and_then(|f| f.get("name"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let args = func
        .and_then(|f| f.get("arguments"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    match tools.iter_mut().find(|(i, _, _, _, _)| *i == index) {
        Some(entry) => {
            if !id.is_empty() {
                entry.1 = id;
            }
            if !name.is_empty() {
                entry.3 = name;
            }
            if incremental {
                entry.4.push_str(&args);
            } else if !args.is_empty() {
                entry.4 = args;
            }
        }
        None => tools.push((index, id, kind, name, args)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn aggregate_keeps_streamed_tool_calls() {
        // 这条路径（上游只收流式 → 聚合成非流式）原先**完全丢弃** tool_calls，
        // 客户端表现为「模型说了段计划然后停住」，一次工具都不执行
        let chunks = vec![
            json!({"id": "c1", "model": "m", "choices": [
                {"index": 0, "delta": {"role": "assistant", "content": "我先读文件。"}}]}),
            json!({"choices": [{"index": 0, "delta": {"tool_calls": [
                {"index": 0, "id": "call_1", "type": "function",
                 "function": {"name": "read_file", "arguments": ""}}]}}]}),
            json!({"choices": [{"index": 0, "delta": {"tool_calls": [
                {"index": 0, "function": {"arguments": "{\"path\":"}}]}}]}),
            json!({"choices": [{"index": 0, "delta": {"tool_calls": [
                {"index": 0, "function": {"arguments": "\"a.txt\"}"}}]}}]}),
            json!({"choices": [{"index": 0, "delta": {}, "finish_reason": "tool_calls"}]}),
        ];
        let out = aggregate_chat_chunks(&chunks, "m");
        let msg = &out["choices"][0]["message"];
        assert_eq!(msg["content"], json!("我先读文件。"));
        assert_eq!(msg["tool_calls"].as_array().unwrap().len(), 1, "{msg}");
        assert_eq!(msg["tool_calls"][0]["id"], json!("call_1"));
        assert_eq!(msg["tool_calls"][0]["function"]["name"], json!("read_file"));
        // arguments 分三段送来，必须拼回完整 JSON
        assert_eq!(
            msg["tool_calls"][0]["function"]["arguments"],
            json!("{\"path\":\"a.txt\"}")
        );
        assert_eq!(out["choices"][0]["finish_reason"], json!("tool_calls"));
    }

    #[test]
    fn tool_calls_without_index_are_slotted_by_id() {
        // 2026-12-05 修正：上游不给 index 时，原先全部并进 0 号槽 ——
        // 两个调用会拼成一个畸形调用（参数串在一起、名字被后者覆盖）。
        let chunks = vec![
            json!({"choices": [{"index": 0, "delta": {"tool_calls": [
                {"id": "call_a", "type": "function",
                 "function": {"name": "read_file", "arguments": "{\"path\":\"a\"}"}}]}}]}),
            json!({"choices": [{"index": 0, "delta": {"tool_calls": [
                {"id": "call_b", "type": "function",
                 "function": {"name": "write_file", "arguments": "{\"path\":\"b\"}"}}]}}]}),
            // 同一 id 的后续增量帧必须接回自己的槽
            json!({"choices": [{"index": 0, "delta": {"tool_calls": [
                {"id": "call_a", "function": {"arguments": ",\"x\":1}"}}]}}]}),
        ];
        let out = aggregate_chat_chunks(&chunks, "m");
        let calls = out["choices"][0]["message"]["tool_calls"].as_array().unwrap();
        assert_eq!(calls.len(), 2, "两个调用必须各占一槽: {calls:?}");
        assert_eq!(calls[0]["id"], json!("call_a"));
        assert_eq!(calls[0]["function"]["name"], json!("read_file"));
        assert_eq!(
            calls[0]["function"]["arguments"],
            json!("{\"path\":\"a\"},\"x\":1}"),
            "同 id 的增量要接回自己的槽（增量按原样拼接）"
        );
        assert_eq!(calls[1]["id"], json!("call_b"));
        assert_eq!(calls[1]["function"]["name"], json!("write_file"));
        assert_eq!(calls[1]["function"]["arguments"], json!("{\"path\":\"b\"}"));
    }

    #[test]
    fn tool_calls_without_index_or_id_open_new_slots() {
        // 纯增量帧（既无 index 也无 id）不能并进 0 号槽，否则会污染已有调用
        let chunks = vec![
            json!({"choices": [{"index": 0, "delta": {"tool_calls": [
                {"function": {"name": "first", "arguments": "{}"}}]}}]}),
            json!({"choices": [{"index": 0, "delta": {"tool_calls": [
                {"function": {"name": "second", "arguments": "{}"}}]}}]}),
        ];
        let out = aggregate_chat_chunks(&chunks, "m");
        let calls = out["choices"][0]["message"]["tool_calls"].as_array().unwrap();
        assert_eq!(calls.len(), 2, "{calls:?}");
        assert_eq!(calls[0]["function"]["name"], json!("first"));
        assert_eq!(calls[1]["function"]["name"], json!("second"));
    }

    #[test]
    fn aggregate_picks_up_tool_calls_sent_as_message() {
        // 少数上游在流中间用 message.tool_calls 一次给全（arguments 不是增量）
        let chunks = vec![
            json!({"id": "c2", "choices": [{"index": 0, "delta": {"content": "改首页。"}}]}),
            json!({"choices": [{"index": 0, "delta": {},
                "message": {"tool_calls": [
                    {"index": 0, "id": "call_x", "type": "function",
                     "function": {"name": "edit", "arguments": "{\"file\":\"a\"}"}}]}}]}),
        ];
        let out = aggregate_chat_chunks(&chunks, "m");
        let msg = &out["choices"][0]["message"];
        assert_eq!(msg["tool_calls"][0]["function"]["name"], json!("edit"));
        assert_eq!(msg["tool_calls"][0]["function"]["arguments"], json!("{\"file\":\"a\"}"));
        // 上游没给 finish_reason 时补 tool_calls，客户端才会去执行
        assert_eq!(out["choices"][0]["finish_reason"], json!("tool_calls"));
    }

    #[test]
    fn aggregate_leaves_finish_reason_alone_without_tool_calls() {
        let chunks = vec![json!({"choices": [{"index": 0, "delta": {"content": "hi"}}]})];
        let out = aggregate_chat_chunks(&chunks, "m");
        assert!(out["choices"][0]["finish_reason"].is_null());
        assert!(out["choices"][0]["message"].get("tool_calls").is_none());
    }

    #[test]
    fn aggregate_concatenates_content_and_keeps_last_finish_reason() {
        // 上游只收流式时，代理要把 SSE 聚合成单个 chat.completion 交回客户端
        let chunks = vec![
            json!({"id":"gen-1","model":"hy3","created":1700000000,
                   "choices":[{"index":0,"delta":{"role":"assistant"},"finish_reason":null}]}),
            json!({"id":"gen-1","choices":[{"index":0,"delta":{"reasoning_content":"在想"},"finish_reason":null}]}),
            json!({"id":"gen-1","choices":[{"index":0,"delta":{"content":"在标准"},"finish_reason":null}]}),
            json!({"id":"gen-1","choices":[{"index":0,"delta":{"content":"模型"},"finish_reason":null}]}),
            json!({"id":"gen-1","choices":[{"index":0,"delta":{},"finish_reason":"stop"}],
                   "usage":{"prompt_tokens":23,"completion_tokens":2,"total_tokens":25}}),
        ];
        let out = aggregate_chat_chunks(&chunks, "hy3");
        assert_eq!(out["object"], "chat.completion");
        assert_eq!(out["id"], "gen-1");
        assert_eq!(out["model"], "hy3");
        assert_eq!(out["created"], 1700000000);
        assert_eq!(out["choices"][0]["message"]["role"], "assistant");
        assert_eq!(out["choices"][0]["message"]["content"], "在标准模型", "content 要按顺序拼接");
        assert_eq!(
            out["choices"][0]["message"]["reasoning_content"], "在想",
            "思维链也要聚合（WorkBuddy 的 hy3 会单独给这个字段）"
        );
        assert_eq!(out["choices"][0]["finish_reason"], "stop", "取最后一个非空 finish_reason");
        assert_eq!(out["usage"]["total_tokens"], 25, "上游给了 usage 就沿用");
    }

    #[test]
    fn aggregate_yields_valid_shape_when_nothing_usable_arrived() {
        // 没有内容也要给出合法结构，客户端才不会解析崩
        let out = aggregate_chat_chunks(&[], "hy3");
        assert_eq!(out["object"], "chat.completion");
        assert_eq!(out["model"], "hy3");
        assert_eq!(out["choices"][0]["message"]["content"], "");
        assert!(out["choices"][0]["finish_reason"].is_null());
    }

    #[test]
    fn aggregate_uses_fallback_model_when_upstream_omits_it() {
        // 上游没给 model 时用我们请求时用的那个，别让客户端拿到空 model
        let chunks = vec![json!({"choices":[{"index":0,"delta":{"content":"x"},"finish_reason":null}]})];
        let out = aggregate_chat_chunks(&chunks, "hy4-preview");
        assert_eq!(out["model"], "hy4-preview");
        assert_eq!(out["id"], "gen-aggregated", "要有个稳定的 id");
    }

    #[test]
    fn aggregate_ignores_chunks_without_choices() {
        // 用量汇总之类的帧可能没有 choices，跳过而不是崩
        let chunks = vec![
            json!({"id":"g1"}),
            json!({"id":"g1","choices":[{"index":0,"delta":{"content":"ok"},"finish_reason":null}]}),
        ];
        let out = aggregate_chat_chunks(&chunks, "m");
        assert_eq!(out["choices"][0]["message"]["content"], "ok");
        assert_eq!(out["id"], "g1");
    }
}
