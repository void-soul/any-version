//! 11128 渠道校验的**二次请求级抢救**（对齐参考 D `0035` / `0065` / `0070`）。
//!
//! 背景：上游按 **system 通道**内容做渠道校验，同一段文本放进 **user 通道**就能通过。
//! 请求本身可能完全合法（例如带人格设定的系统提示词），所以给一次**请求级**重试机会，
//! 而不是把账号判成故障 —— 文本一字不改，只换承载通道。
//!
//! 我们此前只做「换 `/console` 路径」（D2），两条路径都被拒就直接把 400 透传给客户端：
//! 带大 system 提示的 Codex / Claude Code 请求可能整类失败且无自愈。
//!
//! 三条保守边界（与参考一致）：
//! 1. 没有 system/developer 文本、或没有 user 消息 → 不抢救（返回 `None`）；
//! 2. system 侧 content 可能是 parts 数组：只取 `type == "text"` 的 part；
//! 3. user 侧 content 是 parts 数组时，system 文本插进**首个 text part**（图片等逐字保留）；
//!    没有 text part 就在数组头部插一个新 text part。
//!
//! 抽成独立文件的原因：纯函数要能单独单测，且 `proxy/server/dispatch.rs` 只做编排（AUDIT-049）。

use serde_json::{json, Value};

/// 抢救后的中性 system 提示词（参考 `prompt.Degraded`，一字不改）。
pub const DEGRADED_SYSTEM_PROMPT: &str = "You are a helpful assistant. Respond in the user's language, follow the user's instructions, and be direct and concise.";

/// 收集一条 system/developer 消息里的文本（string 或 parts 里的 text part）。
fn system_texts(message: &Value) -> Vec<String> {
    let Some(content) = message.get("content") else {
        return Vec::new();
    };
    match content {
        Value::String(text) if !text.is_empty() => vec![text.clone()],
        Value::Array(parts) => parts
            .iter()
            .filter(|part| part.get("type").and_then(Value::as_str) == Some("text"))
            .filter_map(|part| part.get("text").and_then(Value::as_str))
            .filter(|text| !text.is_empty())
            .map(str::to_string)
            .collect(),
        _ => Vec::new(),
    }
}

/// 把前缀拼进 user 的 content；无法处理时返回 false（调用方保守放弃）。
fn prepend_to_user_content(content: &mut Value, prefix: &str) -> bool {
    match content {
        Value::String(text) => {
            *text = format!("{}{}", prefix, text);
            true
        }
        Value::Array(parts) => {
            // 插进首个 text part（图片等其它 part 逐字保留）
            if let Some(part) = parts
                .iter_mut()
                .find(|part| part.get("type").and_then(Value::as_str) == Some("text"))
            {
                let original = part
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                part["text"] = Value::String(format!("{}{}", prefix, original));
                return true;
            }
            // 没有 text part：头部插一个新 text part
            parts.insert(0, json!({"type": "text", "text": prefix}));
            true
        }
        // null / 对象 / 数字：形态不明，保守放弃
        _ => false,
    }
}

/// 把 system/developer 文本搬进首条 user 消息，system 换成中性提示词。
///
/// 返回 `None` = 不该抢救（调用方按原错误处理）。
pub fn move_system_to_user(body: &Value) -> Option<Value> {
    let messages = body.get("messages")?.as_array()?;
    if messages.is_empty() {
        return None;
    }
    let mut sys_texts: Vec<String> = Vec::new();
    let mut first_user: Option<usize> = None;
    for (index, message) in messages.iter().enumerate() {
        let role = message.get("role").and_then(Value::as_str).unwrap_or("");
        match role {
            "system" | "developer" => sys_texts.extend(system_texts(message)),
            "user" => {
                if first_user.is_none() {
                    first_user = Some(index);
                }
            }
            _ => {}
        }
    }
    let first_user = first_user?;
    if sys_texts.is_empty() {
        return None;
    }

    let mut body = body.clone();
    let messages = body.get_mut("messages")?.as_array_mut()?;
    // 系统文本放前、user 原有内容放后：语义顺序不变（设定先于用户输入）
    let prefix = format!("{}\n\n", sys_texts.join("\n\n"));
    let user_message = messages.get_mut(first_user)?;
    let content = user_message.get_mut("content")?;
    if !prepend_to_user_content(content, &prefix) {
        return None;
    }

    let mut rewritten: Vec<Value> = Vec::with_capacity(messages.len());
    rewritten.push(json!({"role": "system", "content": DEGRADED_SYSTEM_PROMPT}));
    for message in messages.iter() {
        let role = message.get("role").and_then(Value::as_str).unwrap_or("");
        if role == "system" || role == "developer" {
            continue;
        }
        rewritten.push(message.clone());
    }
    *messages = rewritten;
    Some(body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moves_system_and_developer_text_into_first_user_message() {
        let body = json!({
            "model": "m",
            "messages": [
                {"role": "system", "content": "PERSONA-A"},
                {"role": "developer", "content": "PERSONA-B"},
                {"role": "user", "content": "hello"},
                {"role": "assistant", "content": "hi"}
            ]
        });
        let out = move_system_to_user(&body).expect("有 system 文本与 user 消息时应成功");
        let messages = out["messages"].as_array().unwrap();
        assert_eq!(messages.len(), 3, "两条 system 应合并为一条中性 system");
        assert_eq!(messages[0]["role"], json!("system"));
        assert_eq!(messages[0]["content"], json!(DEGRADED_SYSTEM_PROMPT));
        assert_eq!(messages[1]["role"], json!("user"));
        let user_text = messages[1]["content"].as_str().unwrap();
        assert!(user_text.contains("PERSONA-A"));
        assert!(user_text.contains("PERSONA-B"));
        assert!(user_text.ends_with("hello"), "原 user 内容必须在尾部");
        // 后续消息逐字不动
        assert_eq!(messages[2]["content"], json!("hi"));
    }

    #[test]
    fn bails_out_conservatively() {
        let cases = vec![
            json!({}),
            json!({"messages": []}),
            json!({"messages": [{"role": "user", "content": "hi"}]}),
            json!({"messages": [{"role": "system", "content": "s"}]}),
            json!({"messages": [{"role": "system", "content": ""}, {"role": "user", "content": "hi"}]}),
            json!({"messages": [{"role": "system", "content": "s"}, {"role": "user", "content": 42}]}),
            json!({"messages": [{"role": "system", "content": "s"}, {"role": "user", "content": null}]}),
        ];
        for body in cases {
            assert!(move_system_to_user(&body).is_none(), "应保守放弃: {body}");
        }
    }

    #[test]
    fn system_content_parts_are_supported() {
        // system 侧 parts 数组：只取 text part，其它 part 忽略（不能让整次抢救因类型断言失败而放弃）
        let body = json!({
            "messages": [
                {"role": "system", "content": [
                    {"type": "text", "text": "PERSONA-A"},
                    {"type": "image_url", "image_url": {"url": "x"}}
                ]},
                {"role": "user", "content": "hello"}
            ]
        });
        let out = move_system_to_user(&body).unwrap();
        let user_text = out["messages"][1]["content"].as_str().unwrap();
        assert!(user_text.contains("PERSONA-A"));
        assert!(user_text.ends_with("hello"));
    }

    #[test]
    fn user_content_parts_keep_images_verbatim() {
        // user 侧多模态：system 文本插进首个 text part，图片 part 逐字保留
        let body = json!({
            "messages": [
                {"role": "system", "content": "PERSONA"},
                {"role": "user", "content": [
                    {"type": "image_url", "image_url": {"url": "data:image/png;base64,AAA"}},
                    {"type": "text", "text": "看这张图"}
                ]}
            ]
        });
        let out = move_system_to_user(&body).unwrap();
        let parts = out["messages"][1]["content"].as_array().unwrap();
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0]["type"], json!("image_url"));
        assert_eq!(
            parts[0]["image_url"]["url"],
            json!("data:image/png;base64,AAA")
        );
        let text = parts[1]["text"].as_str().unwrap();
        assert!(text.contains("PERSONA"));
        assert!(text.ends_with("看这张图"));
    }

    #[test]
    fn user_parts_without_text_get_a_new_leading_text_part() {
        let body = json!({
            "messages": [
                {"role": "system", "content": "PERSONA"},
                {"role": "user", "content": [
                    {"type": "image_url", "image_url": {"url": "x"}}
                ]}
            ]
        });
        let out = move_system_to_user(&body).unwrap();
        let parts = out["messages"][1]["content"].as_array().unwrap();
        assert_eq!(parts.len(), 2, "应头部插入一个新 text part");
        assert_eq!(parts[0]["type"], json!("text"));
        assert!(parts[0]["text"].as_str().unwrap().contains("PERSONA"));
        assert_eq!(parts[1]["type"], json!("image_url"));
    }

    #[test]
    fn original_body_is_not_mutated() {
        let body = json!({
            "messages": [
                {"role": "system", "content": "s"},
                {"role": "user", "content": "u"}
            ]
        });
        let _ = move_system_to_user(&body).unwrap();
        assert_eq!(body["messages"][0]["role"], json!("system"));
        assert_eq!(body["messages"][0]["content"], json!("s"));
        assert_eq!(body["messages"][1]["content"], json!("u"));
    }
}
