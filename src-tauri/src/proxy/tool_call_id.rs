//! 工具调用身份字段（`id` / `type` / `function.name`）稳定性归一化。
//!
//! 契约来源：workbuddy-manager v2.12.8 补丁 `0081-tool-call-id-stability.patch`
//! （issue #547）：上游后续分片偶发带空 `id`，覆盖会抹掉客户端已存的 `call_id`，
//! 严格客户端（Codex app-server / T3 Code）会直接中断 turn。
//!
//! 规则：
//! - `id` / `type` / `function.name` 只认首个非空（trim 后判断）值，后续分片不得覆盖；
//! - 首片 `id` 缺失/空白 → 生成 `call_wb_<16hex>`，`type` 缺失/空白 → `function`；
//! - 流式透传时后续分片删 `id`；`name` 已发过或为空则删，首片缺 `name` 时允许后续补；
//! - 聚合收尾再兜一次空 `id` / `type`。

use std::collections::HashMap;

use bytes::Bytes;
use futures_util::StreamExt;
use serde_json::{json, Value};

/// 生成缺失或被抹空的工具调用 id（与参考同前缀，便于日志识别）。
pub fn new_tool_call_id() -> String {
    let mut bytes = [0u8; 8];
    if getrandom::getrandom(&mut bytes).is_err() {
        // 极端回退：时间戳 + 进程内计数，至少保证非空且不重复。
        static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let seq = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        bytes = ((nanos as u64) ^ seq.wrapping_mul(0x9e37_79b9_7f4a_7c15)).to_le_bytes();
    }
    let mut id = String::from("call_wb_");
    for byte in bytes {
        use std::fmt::Write as _;
        let _ = write!(id, "{byte:02x}");
    }
    id
}

/// 解析一个工具调用 id：trim 后非空则用它，否则生成兜底 id。
pub fn resolve_tool_call_id(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        new_tool_call_id()
    } else {
        trimmed.to_string()
    }
}

/// `id` 槽位只接受首个非空值（保留 trim 后结果），后续分片不得覆盖。
pub fn keep_first_id(slot: &mut String, candidate: &str) {
    if slot.trim().is_empty() {
        let trimmed = candidate.trim();
        if !trimmed.is_empty() {
            *slot = trimmed.to_string();
        }
    }
}

/// `name` 槽位只接受首个非空值（trim 仅用于判空，原文保留）；首片缺失时允许后续补上。
pub fn keep_first_name(slot: &mut String, candidate: &str) {
    if slot.trim().is_empty() && !candidate.trim().is_empty() {
        *slot = candidate.to_string();
    }
}

/// 构造 OpenAI→Anthropic 流式转换里 tool_use 的 `content_block_start` 事件；
/// 若 `id` 迟到期间已累计了参数，同时返回补发的 `input_json_delta` 事件。
pub fn tool_use_events(
    index: usize,
    id: &str,
    name: &str,
    pending_args: &str,
) -> (String, Option<String>) {
    let start = json!({
        "type": "content_block_start",
        "index": index,
        "content_block": {"type": "tool_use", "id": id, "name": name, "input": {}}
    });
    let delta = (!pending_args.is_empty()).then(|| {
        json!({
            "type": "content_block_delta",
            "index": index,
            "delta": {"type": "input_json_delta", "partial_json": pending_args}
        })
    });
    (
        format!("event: content_block_start\ndata: {}\n\n", start),
        delta.map(|ev| format!("event: content_block_delta\ndata: {}\n\n", ev)),
    )
}

/// 聚合路径（`aggregate_chat_chunks`）累计的一条工具调用。
#[derive(Debug, Clone)]
pub struct AggregatedToolCall {
    pub index: u64,
    pub id: String,
    pub kind: String,
    pub name: String,
    pub arguments: String,
}

/// 聚合路径的工具调用累计表。
///
/// `incremental = true`（标准 `delta.tool_calls`）时 `arguments` 是**增量片段**，要接在
/// 已有片段之后；`false`（`message.tool_calls` 一次给全）时直接覆盖。
/// **无 `index` 时按 trim 后的 `id` 归槽**（对齐参考 423d697）：id 也为空就新开一槽，
/// 绝不再默认并进 0 号槽。
#[derive(Debug, Default)]
pub struct ToolCallAccumulator {
    tools: Vec<AggregatedToolCall>,
}

impl ToolCallAccumulator {
    pub fn is_empty(&self) -> bool {
        self.tools.is_empty()
    }

    pub fn push(&mut self, call: &Value, incremental: bool) {
        let raw_id = call.get("id").and_then(|v| v.as_str()).unwrap_or("");
        let id = raw_id.trim();
        let index = match call.get("index").and_then(|v| v.as_u64()) {
            Some(index) => index,
            None => {
                let existing = if id.is_empty() {
                    None
                } else {
                    self.tools.iter().position(|tool| tool.id == id)
                };
                match existing {
                    Some(position) => self.tools[position].index,
                    None => self
                        .tools
                        .iter()
                        .map(|tool| tool.index)
                        .max()
                        .map_or(0, |max| max + 1),
                }
            }
        };
        let func = call.get("function");
        let name = func
            .and_then(|f| f.get("name"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let args = func
            .and_then(|f| f.get("arguments"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let kind = call
            .get("type")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|value| !value.is_empty());

        if let Some(entry) = self.tools.iter_mut().find(|tool| tool.index == index) {
            if entry.id.trim().is_empty() && !id.is_empty() {
                entry.id = id.to_string();
            }
            if entry.kind.trim().is_empty() {
                if let Some(kind) = kind {
                    entry.kind = kind.to_string();
                }
            }
            keep_first_name(&mut entry.name, name);
            if incremental {
                entry.arguments.push_str(args);
            } else if !args.is_empty() {
                entry.arguments = args.to_string();
            }
            return;
        }
        self.tools.push(AggregatedToolCall {
            index,
            id: id.to_string(),
            kind: kind.unwrap_or("function").to_string(),
            name: name.to_string(),
            arguments: args.to_string(),
        });
    }

    /// 收尾：补齐空 `id` / `type`，按累计顺序输出 OpenAI `tool_calls` 数组。
    pub fn into_calls(self) -> Vec<Value> {
        self.tools
            .into_iter()
            .map(|mut tool| {
                if tool.id.trim().is_empty() {
                    tool.id = new_tool_call_id();
                }
                if tool.kind.trim().is_empty() {
                    tool.kind = "function".to_string();
                }
                json!({
                    "id": tool.id,
                    "type": tool.kind,
                    "function": { "name": tool.name, "arguments": tool.arguments }
                })
            })
            .collect()
    }
}

#[derive(Debug, Default)]
struct StreamToolState {
    name_sent: bool,
}

/// 流式透传时的工具调用身份规范化器（按 choice index + tool index 记状态）。
#[derive(Debug, Default)]
pub struct StreamToolCallNormalizer {
    state: HashMap<(i64, i64), StreamToolState>,
}

impl StreamToolCallNormalizer {
    /// 规范化一个 OpenAI `chat.completion.chunk` 的 `delta.tool_calls`；返回是否改动。
    pub fn normalize_chunk(&mut self, obj: &mut Value) -> bool {
        let Some(choices) = obj.get_mut("choices").and_then(|c| c.as_array_mut()) else {
            return false;
        };
        let mut changed = false;
        for (position, choice) in choices.iter_mut().enumerate() {
            let Some(choice_obj) = choice.as_object_mut() else {
                continue;
            };
            let choice_idx = choice_obj
                .get("index")
                .and_then(|v| v.as_i64())
                .unwrap_or(position as i64);
            let Some(delta) = choice_obj.get_mut("delta").and_then(|d| d.as_object_mut()) else {
                continue;
            };
            let Some(tcs) = delta.get_mut("tool_calls").and_then(|t| t.as_array_mut()) else {
                continue;
            };
            for (tc_pos, tc) in tcs.iter_mut().enumerate() {
                let Some(tc_obj) = tc.as_object_mut() else {
                    continue;
                };
                let tool_idx = tc_obj
                    .get("index")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(tc_pos as i64);
                let key = (choice_idx, tool_idx);
                if let Some(state) = self.state.get_mut(&key) {
                    // 后续分片：删 id（空串/重复 id 覆盖会抹掉客户端已存的 call_id）
                    if tc_obj.remove("id").is_some() {
                        changed = true;
                    }
                    if let Some(func) = tc_obj.get_mut("function").and_then(|f| f.as_object_mut()) {
                        let name = func.get("name").and_then(|v| v.as_str()).unwrap_or("");
                        if state.name_sent || name.trim().is_empty() {
                            if func.remove("name").is_some() {
                                changed = true;
                            }
                        } else {
                            state.name_sent = true;
                        }
                    }
                    continue;
                }
                // 首片：空白/缺失 id 生成兜底，空白/缺失 type 补 function
                let id_blank = tc_obj
                    .get("id")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim().is_empty())
                    .unwrap_or(true);
                if id_blank {
                    let id = new_tool_call_id();
                    tc_obj.insert("id".to_string(), json!(id));
                    changed = true;
                }
                let type_blank = tc_obj
                    .get("type")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim().is_empty())
                    .unwrap_or(true);
                if type_blank {
                    tc_obj.insert("type".to_string(), json!("function"));
                    changed = true;
                }
                let name_sent = tc_obj
                    .get("function")
                    .and_then(|f| f.get("name"))
                    .and_then(|v| v.as_str())
                    .map(|s| !s.trim().is_empty())
                    .unwrap_or(false);
                self.state.insert(key, StreamToolState { name_sent });
            }
        }
        changed
    }
}

/// 给 OpenAI 同协议 SSE 流套上工具调用身份规范化。
///
/// `enabled = false` 时逐块原样透传；开启时也只在需要改动的 `tool_calls` 帧上重序列化，
/// 其余帧连同原始行尾、注释与心跳逐字节保留。
pub fn normalize_openai_stream<S, E>(
    inner: S,
    enabled: bool,
) -> impl futures_util::Stream<Item = Result<Bytes, E>>
where
    S: futures_util::Stream<Item = Result<Bytes, E>> + Send + 'static,
    E: Send + 'static,
{
    async_stream::stream! {
        let mut inner = Box::pin(inner);
        if !enabled {
            while let Some(item) = inner.next().await {
                yield item;
            }
            return;
        }
        let mut normalizer = StreamToolCallNormalizer::default();
        let mut raw = RawEventBuffer::default();
        while let Some(item) = inner.next().await {
            match item {
                Ok(chunk) => {
                    for out in raw.push(&chunk, &mut normalizer) {
                        yield Ok(out);
                    }
                }
                Err(error) => {
                    if let Some(tail) = raw.take_tail() {
                        yield Ok(tail);
                    }
                    yield Err(error);
                    return;
                }
            }
        }
        if let Some(tail) = raw.take_tail() {
            yield Ok(tail);
        }
    }
}

#[derive(Default)]
struct RawEventBuffer {
    buf: Vec<u8>,
}

impl RawEventBuffer {
    fn push(&mut self, data: &[u8], normalizer: &mut StreamToolCallNormalizer) -> Vec<Bytes> {
        self.buf.extend_from_slice(data);
        let mut out = Vec::new();
        while let Some(end) = next_event_end(&self.buf) {
            let event: Vec<u8> = self.buf.drain(..end).collect();
            out.push(normalize_raw_event(event, normalizer));
        }
        out
    }

    fn take_tail(&mut self) -> Option<Bytes> {
        if self.buf.is_empty() {
            None
        } else {
            Some(Bytes::from(std::mem::take(&mut self.buf)))
        }
    }
}

/// 返回「完整 SSE 事件（含结尾空行）」的结束字节位置；`\r` 在末尾时等下一片再判。
fn next_event_end(buf: &[u8]) -> Option<usize> {
    let mut i = 0usize;
    let mut line_start = 0usize;
    while i < buf.len() {
        match buf[i] {
            b'\r' => {
                if i + 1 == buf.len() {
                    return None;
                }
                let line_end = i;
                i += if buf[i + 1] == b'\n' { 2 } else { 1 };
                if line_end == line_start {
                    return Some(i);
                }
                line_start = i;
            }
            b'\n' => {
                let line_end = i;
                i += 1;
                if line_end == line_start {
                    return Some(i);
                }
                line_start = i;
            }
            _ => i += 1,
        }
    }
    None
}

fn normalize_raw_event(event: Vec<u8>, normalizer: &mut StreamToolCallNormalizer) -> Bytes {
    let Ok(text) = std::str::from_utf8(&event) else {
        return Bytes::from(event);
    };
    let Some(data) = crate::proxy::sse::extract_sse_data(text) else {
        return Bytes::from(event);
    };
    if data == "[DONE]" {
        return Bytes::from(event);
    }
    let Ok(mut value) = serde_json::from_str::<Value>(&data) else {
        return Bytes::from(event);
    };
    if !normalizer.normalize_chunk(&mut value) {
        return Bytes::from(event);
    }
    let Ok(serialized) = serde_json::to_string(&value) else {
        return Bytes::from(event);
    };
    match rewrite_data_lines(text, &serialized) {
        Some(rewritten) => Bytes::from(rewritten.into_bytes()),
        None => Bytes::from(event),
    }
}

/// 把事件里的 `data:` 行替换成单行序列化 JSON；其余行（`event:` / 注释 / BOM）与原始行尾保留。
fn rewrite_data_lines(text: &str, serialized: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len() + serialized.len() + 16);
    let mut start = 0usize;
    let mut i = 0usize;
    let mut replaced = false;
    while i < bytes.len() {
        let term_len = match bytes[i] {
            b'\r' => {
                if i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
                    2
                } else {
                    1
                }
            }
            b'\n' => 1,
            _ => {
                i += 1;
                continue;
            }
        };
        let line = &text[start..i];
        let ending = &text[i..i + term_len];
        if line.starts_with("data:") {
            if replaced {
                return None;
            }
            out.push_str("data: ");
            out.push_str(serialized);
            replaced = true;
        } else {
            out.push_str(line);
        }
        out.push_str(ending);
        i += term_len;
        start = i;
    }
    if start < bytes.len() {
        let line = &text[start..];
        if line.starts_with("data:") {
            if replaced {
                return None;
            }
            out.push_str("data: ");
            out.push_str(serialized);
            replaced = true;
        } else {
            out.push_str(line);
        }
    }
    replaced.then_some(out)
}

/// 构造 streaming 透传归一化的子模块测试（独立文件以控制主文件行数）。
#[cfg(test)]
mod tests;
