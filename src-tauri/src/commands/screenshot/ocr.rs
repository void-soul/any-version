//! 系统 OCR（Windows.Media.Ocr）：识别 PNG 图片中的文字。
//!
//! 依赖 Windows 已安装的 OCR 语言包（中文系统一般自带 zh-Hans）。
//! WinRT 异步调用在独立线程里用 `block_on` 阻塞等待。
#![cfg(windows)]

use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Security::Cryptography::CryptographicBuffer;
use windows::Storage::Streams::IBuffer;

/// OCR 前把过大的图片缩到该边长内，兼顾识别速度与精度。
const MAX_OCR_SIDE: u32 = 2000;

fn recognize(engine: &OcrEngine, bgra: &[u8], width: u32, height: u32) -> Result<String, String> {
    let buffer: IBuffer = CryptographicBuffer::CreateFromByteArray(bgra)
        .map_err(|e| format!("准备 OCR 图像失败: {e}"))?;
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
        &buffer,
        BitmapPixelFormat::Bgra8,
        width as i32,
        height as i32,
    )
    .map_err(|e| format!("创建 OCR 位图失败: {e}"))?;
    let op = engine
        .RecognizeAsync(&bitmap)
        .map_err(|e| format!("启动文字识别失败: {e}"))?;
    let result = op.join().map_err(|e| format!("文字识别失败: {e}"))?;
    let lines = result
        .Lines()
        .map_err(|e| format!("读取识别结果失败: {e}"))?;
    let count = lines.Size().map_err(|e| format!("读取识别行数失败: {e}"))?;
    let mut out_lines: Vec<String> = Vec::new();
    for i in 0..count {
        let line = lines.GetAt(i).map_err(|e| format!("读取识别行失败: {e}"))?;
        let words = line.Words().map_err(|e| format!("读取识别词失败: {e}"))?;
        let word_count = words.Size().map_err(|e| format!("读取识别词数失败: {e}"))?;
        let mut texts: Vec<String> = Vec::new();
        for j in 0..word_count {
            let word = words.GetAt(j).map_err(|e| format!("读取识别词失败: {e}"))?;
            let text = word.Text().map_err(|e| format!("读取识别文本失败: {e}"))?;
            let text = text.to_string();
            if !text.trim().is_empty() {
                texts.push(text);
            }
        }
        let joined = join_ocr_words(&texts);
        if !joined.is_empty() {
            out_lines.push(joined);
        }
    }
    Ok(out_lines.join("\n"))
}

/// 创建 OCR 引擎：优先用户配置语言，其次已安装的任意识别语言。
fn create_engine() -> Result<OcrEngine, String> {
    if let Ok(engine) = OcrEngine::TryCreateFromUserProfileLanguages() {
        return Ok(engine);
    }
    if let Ok(langs) = OcrEngine::AvailableRecognizerLanguages() {
        let count = langs.Size().unwrap_or(0);
        for i in 0..count {
            if let Ok(lang) = langs.GetAt(i) {
                if let Ok(engine) = OcrEngine::TryCreateFromLanguage(&lang) {
                    return Ok(engine);
                }
            }
        }
    }
    Err(
        "系统未安装可用的 OCR 语言包，请在 Windows 设置 → 时间和语言 → 语言 中安装对应语言的“光学字符识别”功能"
            .to_string(),
    )
}

/// 识别 PNG 图片字节，返回按行拼接的文本。
pub fn recognize_png(png: &[u8]) -> Result<String, String> {
    let img = image::load_from_memory(png)
        .map_err(|e| format!("解析图片失败: {e}"))?
        .to_rgba8();
    let (w, h) = (img.width(), img.height());
    if w == 0 || h == 0 {
        return Err("图片尺寸无效".to_string());
    }
    let (img, w, h) = if w.max(h) > MAX_OCR_SIDE {
        let scale = MAX_OCR_SIDE as f64 / w.max(h) as f64;
        let nw = ((w as f64 * scale).round() as u32).max(1);
        let nh = ((h as f64 * scale).round() as u32).max(1);
        let resized = image::imageops::resize(&img, nw, nh, image::imageops::FilterType::Triangle);
        (resized, nw, nh)
    } else {
        (img, w, h)
    };
    let mut bgra = img.into_raw();
    for px in bgra.chunks_exact_mut(4) {
        px.swap(0, 2);
        px[3] = 255;
    }
    let engine = create_engine()?;
    recognize(&engine, &bgra, w, h)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CharClass {
    Ascii,
    Cjk,
    Other,
}

fn char_class(c: char) -> CharClass {
    if c.is_ascii_alphanumeric() {
        CharClass::Ascii
    } else if is_cjk(c) {
        CharClass::Cjk
    } else {
        CharClass::Other
    }
}

fn is_cjk(c: char) -> bool {
    matches!(
        c as u32,
        0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF | 0x3000..=0x303F | 0x3040..=0x30FF | 0xAC00..=0xD7AF
    )
}

/// 把一行内的 OCR 词拼成文本：
/// - 中文 / 日文等 CJK 词之间不加空格；
/// - ASCII 词与 ASCII 词、ASCII 词与 CJK 词之间加空格；
/// - 纯标点词按原文直接拼接。
pub fn join_ocr_words(words: &[String]) -> String {
    let mut out = String::new();
    let mut prev_end: Option<CharClass> = None;
    for raw in words {
        let word = raw.trim();
        if word.is_empty() {
            continue;
        }
        let first = word
            .chars()
            .map(char_class)
            .find(|c| *c != CharClass::Other);
        if let (Some(prev), Some(cur)) = (prev_end, first) {
            let need_space = matches!(
                (prev, cur),
                (CharClass::Ascii, CharClass::Ascii)
                    | (CharClass::Ascii, CharClass::Cjk)
                    | (CharClass::Cjk, CharClass::Ascii)
            );
            if need_space {
                out.push(' ');
            }
        }
        out.push_str(word);
        if let Some(end) = word
            .chars()
            .rev()
            .map(char_class)
            .find(|c| *c != CharClass::Other)
        {
            prev_end = Some(end);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn join_keeps_cjk_without_spaces_and_spaces_ascii_words() {
        assert_eq!(
            join_ocr_words(&words(&["你", "好", "世", "界"])),
            "你好世界"
        );
        assert_eq!(join_ocr_words(&words(&["Hello", "world"])), "Hello world");
        assert_eq!(
            join_ocr_words(&words(&["Hello,", "world!"])),
            "Hello, world!"
        );
    }

    #[test]
    fn join_spaces_between_cjk_and_ascii() {
        assert_eq!(
            join_ocr_words(&words(&["使用", "React", "框架"])),
            "使用 React 框架"
        );
        assert_eq!(join_ocr_words(&words(&["版本", "2.0"])), "版本 2.0");
    }

    #[test]
    fn join_does_not_space_before_punctuation() {
        assert_eq!(
            join_ocr_words(&words(&["你好", "，", "世界"])),
            "你好，世界"
        );
        assert_eq!(join_ocr_words(&words(&["100", "%"])), "100%");
    }

    #[test]
    fn join_handles_empty_words() {
        assert_eq!(join_ocr_words(&words(&["", "  ", "abc"])), "abc");
        assert_eq!(join_ocr_words(&[]), "");
    }
}
