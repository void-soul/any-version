use super::*;

/// 是否为 URL / shell 协议目标（http(s)/ftp/mailto/file 等）。
/// 避免把 `https://example.com` 误判为 `.com` 可执行程序。
pub(super) fn looks_like_url(file: &str) -> bool {
    let lower = file.trim().to_ascii_lowercase();
    lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("ftp://")
        || lower.starts_with("ftps://")
        || lower.starts_with("mailto:")
        || lower.starts_with("file://")
}

/// 抓取网页标题和高清 Favicon
pub async fn fetch_url_metadata(url_str: &str) -> Result<UrlMetadata, String> {
    fetch_url_metadata_with_timeout(url_str, std::time::Duration::from_secs(6)).await
}

/// 抓取网页标题和高清 Favicon（可自定义超时，用于检测时使用更短超时）
pub async fn fetch_url_metadata_with_timeout(
    url_str: &str,
    timeout: std::time::Duration,
) -> Result<UrlMetadata, String> {
    let parsed_url = reqwest::Url::parse(url_str).map_err(|e| format!("无效的网址: {}", e))?;
    let client = reqwest::Client::builder()
        .timeout(timeout)
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36")
        .build()
        .map_err(|e| e.to_string())?;

    let res = client
        .get(parsed_url.clone())
        .send()
        .await
        .map_err(|e| format!("请求失败: {}", e))?;
    let content_type = res
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    let bytes = res.bytes().await.unwrap_or_default();
    let body = decode_html_bytes(&bytes, &content_type);

    // 解析 Title
    let title = if let Some(start) = body.to_lowercase().find("<title") {
        if let Some(tag_end) = body[start..].find('>') {
            let content_start = start + tag_end + 1;
            if let Some(end) = body[content_start..].to_lowercase().find("</title>") {
                body[content_start..content_start + end].trim().to_string()
            } else {
                parsed_url.host_str().unwrap_or(url_str).to_string()
            }
        } else {
            parsed_url.host_str().unwrap_or(url_str).to_string()
        }
    } else {
        parsed_url.host_str().unwrap_or(url_str).to_string()
    };

    // 尝试获取 Favicon
    let mut icon_url = None;
    // 1. 从 link rel="icon" 或 rel="shortcut icon" 查找
    let lower_body = body.to_lowercase();
    if let Some(link_idx) = lower_body
        .find("rel=\"icon\"")
        .or_else(|| lower_body.find("rel=\"shortcut icon\""))
    {
        let tag_start = body[..link_idx].rfind('<').unwrap_or(0);
        let tag_end = body[link_idx..]
            .find('>')
            .map(|i| link_idx + i)
            .unwrap_or(body.len());
        let tag_str = &body[tag_start..tag_end];
        if let Some(href_idx) = tag_str.to_lowercase().find("href=\"") {
            let val_start = href_idx + 6;
            if let Some(quote_end) = tag_str[val_start..].find('"') {
                let href_val = &tag_str[val_start..val_start + quote_end];
                if let Ok(joined) = parsed_url.join(href_val) {
                    icon_url = Some(joined);
                }
            }
        }
    }

    if icon_url.is_none() {
        if let Ok(default_favicon) = parsed_url.join("/favicon.ico") {
            icon_url = Some(default_favicon);
        }
    }

    let mut icon_base64 = None;
    if let Some(fav_url) = icon_url {
        if let Ok(fav_res) = client.get(fav_url).send().await {
            if fav_res.status().is_success() {
                if let Ok(bytes) = fav_res.bytes().await {
                    if !bytes.is_empty() {
                        let mime = "image/x-icon";
                        let encoded = general_purpose::STANDARD.encode(&bytes);
                        icon_base64 = Some(format!("data:{};base64,{}", mime, encoded));
                    }
                }
            }
        }
    }

    Ok(UrlMetadata {
        title,
        icon: icon_base64,
        url: url_str.to_string(),
    })
}

/// 从 Content-Type 里取 charset 参数（如 `text/html; charset=gb2312`）。
fn extract_charset_label(text: &str) -> Option<String> {
    let lower = text.to_ascii_lowercase();
    let idx = lower.find("charset=")? + "charset=".len();
    let rest = text[idx..].trim_start();
    let rest = rest
        .strip_prefix('"')
        .or_else(|| rest.strip_prefix('\''))
        .unwrap_or(rest);
    let end = rest
        .find(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_' && c != '.')
        .unwrap_or(rest.len());
    let label = rest[..end].trim();
    (!label.is_empty()).then(|| label.to_string())
}

fn charset_label(content_type: &str) -> Option<String> {
    extract_charset_label(content_type)
}

/// 从 HTML 头部（<meta charset> / <meta http-equiv content="...charset=...">）取字符集。
fn meta_charset(bytes: &[u8]) -> Option<String> {
    // 只看前 2 KiB：charset 声明按规范必须在头部。
    let head = &bytes[..bytes.len().min(2048)];
    let text = String::from_utf8_lossy(head);
    extract_charset_label(&text)
}

/// 解码网页字节为文本。
///
/// 顺序：Content-Type 的 charset → BOM → HTML meta charset → UTF-8 → GBK。
/// 背景：不少中文站点返回 GBK(936) 却不带 charset 声明，reqwest 的 `text()`
/// 会按 UTF-8 解码，标题/正文整片变成乱码（表现为「添加网址项目时名字乱码」）。
fn decode_html_bytes(bytes: &[u8], content_type: &str) -> String {
    if let Some(label) = charset_label(content_type) {
        if let Some(encoding) = encoding_rs::Encoding::for_label(label.as_bytes()) {
            let (cow, _, _) = encoding.decode(bytes);
            return cow.into_owned();
        }
    }
    if let Some((encoding, _)) = encoding_rs::Encoding::for_bom(bytes) {
        let (cow, _, _) = encoding.decode(bytes);
        return cow.into_owned();
    }
    if let Some(label) = meta_charset(bytes) {
        if let Some(encoding) = encoding_rs::Encoding::for_label(label.as_bytes()) {
            let (cow, _, _) = encoding.decode(bytes);
            return cow.into_owned();
        }
    }
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_string(),
        Err(_) => {
            let (cow, _, _) = encoding_rs::GBK.decode(bytes);
            cow.into_owned()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_gbk_page_without_charset_header() {
        // 「中文标题」编码为 GBK
        let bytes = [0xD6, 0xD0, 0xCE, 0xC4, 0xB1, 0xEA, 0xCC, 0xE2];
        assert_eq!(decode_html_bytes(&bytes, "text/html"), "中文标题");
    }

    #[test]
    fn prefers_charset_declared_in_content_type() {
        let bytes = [0xD6, 0xD0, 0xCE, 0xC4];
        assert_eq!(
            decode_html_bytes(&bytes, "text/html; charset=gb2312"),
            "中文"
        );
    }

    #[test]
    fn detects_charset_from_meta_tag() {
        let mut html = Vec::from("<html><head><meta charset=\"gbk\"><title>".as_bytes());
        html.extend_from_slice(&[0xD6, 0xD0, 0xCE, 0xC4]);
        assert!(decode_html_bytes(&html, "text/html").contains("中文"));
    }

    #[test]
    fn keeps_utf8_pages_intact() {
        let bytes = "<title>中文</title>".as_bytes();
        assert_eq!(
            decode_html_bytes(bytes, "text/html; charset=utf-8"),
            "<title>中文</title>"
        );
    }

    #[test]
    fn parses_charset_label_from_various_headers() {
        assert_eq!(
            charset_label("text/html; charset=GBK").as_deref(),
            Some("GBK")
        );
        assert_eq!(
            charset_label("text/html;charset=\"utf-8\"").as_deref(),
            Some("utf-8")
        );
        assert_eq!(charset_label("text/html"), None);
    }
}
