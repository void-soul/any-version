//! 非对话模型的判定规则（模型目录剔除）。
//!
//! 对齐参考 D `server/services/tencent.py::_non_chat_model`（issue #461）：
//! 选中视频 / 音频模型**必然失败**，而失败信息讲的是「模型不支持」，
//! 用户很难判断是网关的问题还是模型本身不能这么用 —— 所以目录里必须剔掉。
//!
//! 抽成独立文件的原因：`proxy/convert.rs` 在 `scripts/large-file-baseline.json` 的
//! 存量白名单里（只许收缩），新增规则不能继续堆在它里面（AUDIT-049）。
//!
//! 参考侧的三条判定顺序（顺序本身是语义）：
//! 1. tag 命中非对话白名单（**大小写不敏感**）；
//! 2. **多模态对话优先放行**（`understanding` / `-vl` / `vision` / `omni` 等）：
//!    它们能读图/视频但产出仍是文本，剔掉就是误伤 —— 宁可漏剔一个，也别剔掉能用的；
//! 3. id 以 `-video` / `-tts` / `-audio` **结尾**，或含生成类**片段**。
//!
//! 为什么片段收得紧：裸 `video` 会把「视频理解」这类多模态对话模型也剔掉。

use serde_json::Value;

/// 非对话模型的 tag（图片 / 视频 / 音频生成）。
pub const NON_CHAT_TAGS: &[&str] = &[
    "text-to-image",
    "text-to-video",
    "image-to-video",
    "image-to-image",
    "text-to-speech",
    "text-to-audio",
    "video-generation",
    "audio-generation",
    // 保留字，防上游将来用更宽的名字
    "video",
    "audio",
];

/// id 里出现这些**完整片段**即视为非对话模型。
pub const NON_CHAT_ID_MARKERS: &[&str] = &[
    "-video-", // kling-video-v3 / minimax-video-h3 这类
    "video-gen",
    "-tts",
    "tts-",
    "text-to-image",
    "image-to-video",
    "image-to-image",
    "-audio-gen",
    "audio-gen-",
];

/// id 以这些**结尾**的也剔（`hunyuan-video` 这种没有后缀版本号，上面那组片段匹配不到）。
///
/// 单独一组而不是塞进片段组：「结尾」比「片段」更强 ——
/// `xxx-video` 一定是视频模型，而 `video-xxx` 可能是视频理解。
pub const NON_CHAT_ID_SUFFIXES: &[&str] = &["-video", "-tts", "-audio"];

/// 明确是**多模态对话**的 id 片段（先于非对话规则判定）。
pub const CHAT_MULTIMODAL_MARKERS: &[&str] = &[
    "understanding",
    "-vl",
    "vl-",
    "vision",
    "multimodal",
    "omni",
];

/// `tags` 数组是否命中非对话 tag（大小写不敏感、去首尾空白）。
pub fn has_non_chat_tag(tags: Option<&Value>) -> bool {
    let Some(items) = tags.and_then(Value::as_array) else {
        return false;
    };
    items.iter().any(|tag| {
        tag.as_str()
            .map(|text| {
                let normalized = text.trim().to_ascii_lowercase();
                NON_CHAT_TAGS.contains(&normalized.as_str())
            })
            .unwrap_or(false)
    })
}

/// 模型 id（小写）是否属于非对话模型。
///
/// 调用方负责先 `to_ascii_lowercase()`；多模态对话标记优先放行。
pub fn is_non_chat_model_id(id_lower: &str) -> bool {
    if CHAT_MULTIMODAL_MARKERS
        .iter()
        .any(|marker| id_lower.contains(marker))
    {
        return false;
    }
    if NON_CHAT_ID_SUFFIXES
        .iter()
        .any(|suffix| id_lower.ends_with(suffix))
    {
        return true;
    }
    NON_CHAT_ID_MARKERS
        .iter()
        .any(|marker| id_lower.contains(marker))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn video_and_audio_models_are_dropped() {
        // 后缀形态（hunyuan-video 这种没有版本号的）
        assert!(is_non_chat_model_id("hunyuan-video"));
        assert!(is_non_chat_model_id("some-tts"));
        assert!(is_non_chat_model_id("x-audio"));
        // 片段形态
        assert!(is_non_chat_model_id("kling-video-v3"));
        assert!(is_non_chat_model_id("minimax-video-h3"));
        assert!(is_non_chat_model_id("some-video-gen-1"));
        assert!(is_non_chat_model_id("foo-tts-bar"));
        assert!(is_non_chat_model_id("audio-gen-pro"));
    }

    #[test]
    fn multimodal_chat_models_are_kept() {
        // 能读视频/图片但产出文本：剔掉就是误伤
        assert!(!is_non_chat_model_id("video-understanding-pro"));
        assert!(!is_non_chat_model_id("qwen-vl-max"));
        assert!(!is_non_chat_model_id("vl-chat"));
        assert!(!is_non_chat_model_id("gpt-vision"));
        assert!(!is_non_chat_model_id("gemini-omni"));
        assert!(!is_non_chat_model_id("multimodal-chat"));
        // 正常聊天模型不受影响
        assert!(!is_non_chat_model_id("deepseek-v3"));
        assert!(!is_non_chat_model_id("hunyuan-pro"));
    }

    #[test]
    fn tags_are_compared_case_insensitively() {
        assert!(has_non_chat_tag(Some(&json!(["text-to-video"]))));
        assert!(has_non_chat_tag(Some(&json!(["Text-To-Speech"]))));
        assert!(has_non_chat_tag(Some(&json!([" text-to-audio "]))));
        assert!(has_non_chat_tag(Some(&json!(["video-generation"]))));
        assert!(has_non_chat_tag(Some(&json!(["chat", "image-to-video"]))));
        // 缺失 / 空 / 非字符串都不剔
        assert!(!has_non_chat_tag(None));
        assert!(!has_non_chat_tag(Some(&json!([]))));
        assert!(!has_non_chat_tag(Some(&json!(["chat", "reasoning"]))));
        assert!(!has_non_chat_tag(Some(&json!([1, 2]))));
        assert!(!has_non_chat_tag(Some(&json!("text-to-video"))));
    }
}
