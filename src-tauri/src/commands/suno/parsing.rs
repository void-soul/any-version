use super::*;

// ─── HTML 解析（RSC payload） ───

/// 从主页 HTML 提取全部歌曲。
///
/// 歌曲数据内嵌在 RSC payload 里，形如 `...\"content_item\":{\"status\":\"complete\",...}`。
/// 策略：先把 `\"` 反转义成 `"`，再用括号配对把每个 `content_item` 的 JSON 对象整段抠出来
/// 交给 `serde_json` 解析——不依赖整页是合法 JSON（RSC 流不是）。
pub fn parse_profile_html(html: &str) -> Result<Vec<SunoSong>, String> {
    if html.len() > 16 * 1024 * 1024 { return Err("主页超过16MiB解析预算".into()); }
    // 反转义 JSON 引号：RSC payload 里的字符串是 `\"` 转义的
    let unescaped = html.replace("\\\"", "\"");
    let mut songs: Vec<SunoSong> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();

    let mut search_from = 0usize;
    while let Some(pos) = find_content_item_brace(&unescaped, search_from) {
        if songs.len() >= PAGE_MAX_ITEMS { break; }
        let Some(obj) = extract_json_object(&unescaped, pos) else {
            search_from = pos + 1;
            continue;
        };
        // 只前进一个字符，不跳过整段对象：`content_item` 可能是 feed 容器
        // （内层 `items[]` 里还嵌套每首歌自己的 `content_item`/`contentItem`），跳过去会漏掉全部歌曲。
        search_from = pos + 1;

        let Ok(value) = serde_json::from_str::<serde_json::Value>(obj) else {
            continue;
        };
        if let Some(song) = parse_content_item(&value) {
            if seen.insert(song.id.clone()) {
                songs.push(song);
            }
        }
    }

    if songs.is_empty() {
        return Err("没有解析到任何歌曲（页面结构可能已变化，或该主页没有公开歌曲）".to_string());
    }
    Ok(songs)
}

/// 在文本里找下一个歌曲条目的 JSON 对象 `{` 下标。
/// 新版 RSC 里内层项常是 `"content_item":"$40:props:..."` 字符串引用——遇到非 `{` 必须
/// 跳过继续找，不能返回 None 提前终止整页扫描。同时兼容 React Query 脱水数据的 camelCase `contentItem`。
pub(super) fn find_content_item_brace(text: &str, mut from: usize) -> Option<usize> {
    let markers = ["\"content_item\":", "\"contentItem\":"];
    loop {
        if from >= text.len() { return None; }
        let tail = &text[from..];
        let mut best: Option<(usize, usize)> = None;
        for (mi, marker) in markers.iter().enumerate() {
            if let Some(rel) = tail.find(marker) {
                if best.map(|(b, _)| rel < b).unwrap_or(true) {
                    best = Some((rel, mi));
                }
            }
        }
        let (rel, mi) = best?;
        let marker_start = from + rel;
        let mut idx = marker_start + markers[mi].len();
        while idx < text.len() {
            match text.as_bytes()[idx] {
                b'{' => return Some(idx),
                b' ' | b'\n' | b'\r' | b'\t' => idx += 1,
                _ => break,
            }
        }
        from = marker_start + 1;
    }
}

/// 从 `{` 开始提取配对的 JSON 对象子串（处理字符串里的 `{}` 与转义）。
pub(super) fn extract_json_object(text: &str, start: usize) -> Option<&str> {
    let bytes = text.as_bytes();
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    for i in start..text.len() {
        let c = bytes[i] as char;
        if in_string {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_string = false;
            }
        } else {
            match c {
                '"' => in_string = true,
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(&text[start..=i]);
                    }
                }
                _ => {}
            }
        }
    }
    None
}

/// 从 `content_item`（snake_case）或 `contentItem`（camelCase）对象提取歌曲字段（`status != complete` 跳过）。
/// 音源优先取 `media_urls`/`mediaUrls` 里 progressive 的 m4a（新版匿名可下的加密 m4a），无则回退 `video_url`。
pub(super) fn parse_content_item(item: &serde_json::Value) -> Option<SunoSong> {
    let status = item.get("status").and_then(|v| v.as_str()).unwrap_or("");
    if status != "complete" {
        return None;
    }
    let id = item.get("id")?.as_str()?.to_string();
    let title = item
        .get("title")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("Untitled")
        .to_string();
    let media_key = if item.get("media_urls").is_some() { "media_urls" } else { "mediaUrls" };
    let media_url = item
        .get(media_key)
        .and_then(|v| v.as_array())
        .and_then(|arr| {
            arr.iter()
                .find(|m| m.get("delivery").and_then(|d| d.as_str()) == Some("progressive"))
                .or_else(|| arr.first())
        })
        .and_then(|m| m.get("url"))
        .and_then(|u| u.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());
    let audio_url = match media_url.or_else(|| item.get("video_url").and_then(|v| v.as_str()).map(|s| s.to_string())) {
        Some(u) => u,
        None => return None,
    };
    let image_url = item
        .get("image_large_url")
        .or_else(|| item.get("imageLargeUrl"))
        .or_else(|| item.get("image_url"))
        .or_else(|| item.get("imageUrl"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let play_count = item
        .get("play_count")
        .or_else(|| item.get("playCount"))
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    Some(SunoSong {
        id,
        title,
        audio_url,
        image_url,
        play_count,
        downloaded: false,
    })
}
