//! 截图图片数据：base64 PNG 解码、保存路径与剪贴板写入。
use std::path::{Path, PathBuf};

use base64::Engine;

/// 截图的默认保存目录名（位于 data_dir 下）。
pub const DEFAULT_SAVE_DIR_NAME: &str = "Screenshots";

/// 解析 base64（兼容带 `data:image/png;base64,` 前缀的写法），并校验 PNG 签名。
pub fn decode_png_base64(data: &str) -> Result<Vec<u8>, String> {
    let trimmed = data.trim();
    let payload = match trimmed.strip_prefix("data:") {
        Some(rest) => rest.split_once(',').map(|(_, p)| p).unwrap_or(trimmed),
        None => trimmed,
    };
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(payload.trim())
        .map_err(|e| format!("图片数据不是有效的 base64: {e}"))?;
    if !bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        return Err("图片数据不是 PNG".to_string());
    }
    Ok(bytes)
}

/// 解码 PNG 为 RGBA 像素（同时用于校验图片完整可读）。
pub fn decode_png_to_rgba(bytes: &[u8]) -> Result<image::RgbaImage, String> {
    image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
        .map(|img| img.to_rgba8())
        .map_err(|e| format!("解析 PNG 失败: {e}"))
}

/// 保存目录：用户配置了非空路径就用它，否则 `<data_dir>/Screenshots`。
pub fn resolve_save_dir(data_dir: &Path, configured: &str) -> PathBuf {
    let trimmed = configured.trim();
    if trimmed.is_empty() {
        data_dir.join(DEFAULT_SAVE_DIR_NAME)
    } else {
        PathBuf::from(trimmed)
    }
}

/// 在指定目录生成不覆盖已有文件的路径：`<stem>.png` 已存在则追加 `_2`、`_3`…
pub fn unique_png_path(dir: &Path, stem: &str) -> PathBuf {
    let first = dir.join(format!("{stem}.png"));
    if !first.exists() {
        return first;
    }
    let mut n = 2u32;
    loop {
        let candidate = dir.join(format!("{stem}_{n}.png"));
        if !candidate.exists() {
            return candidate;
        }
        n = n.saturating_add(1);
    }
}

/// 写入 PNG 文件，返回最终保存的绝对路径字符串。
pub fn save_png_file(dir: &Path, bytes: &[u8]) -> Result<String, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("创建截图目录失败: {e}"))?;
    let stem = format!(
        "Screenshot_{}",
        chrono::Local::now().format("%Y-%m-%d_%H-%M-%S")
    );
    let path = unique_png_path(dir, &stem);
    std::fs::write(&path, bytes).map_err(|e| format!("保存截图失败: {e}"))?;
    Ok(path.to_string_lossy().to_string())
}

/// 把 PNG 以「注册 PNG 格式 + CF_DIB」写入系统剪贴板（复用剪贴板模块的写锁实现）。
pub fn copy_png_to_clipboard(png_bytes: &[u8]) -> Result<(), String> {
    use crate::commands::clipboard::{paste, CF_DIB};
    let rgba = decode_png_to_rgba(png_bytes)?;
    let (w, h) = (rgba.width(), rgba.height());
    let png_fmt = paste::register_format("PNG");
    let entries: Vec<(u32, Vec<u8>)> = vec![
        (png_fmt, png_bytes.to_vec()),
        (CF_DIB, paste::rgba_to_dib(&rgba, w, h)),
    ];
    paste::write_multi(&entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_accepts_plain_and_data_url_base64() {
        let png = crate::commands::screenshot::capture::encode_png(vec![255; 16], 2, 2).unwrap();
        let b64 = base64::engine::general_purpose::STANDARD.encode(&png);
        assert_eq!(decode_png_base64(&b64).unwrap(), png);
        let url = format!("data:image/png;base64,{b64}");
        assert_eq!(decode_png_base64(&url).unwrap(), png);
    }

    #[test]
    fn decode_rejects_non_png_payload() {
        let b64 = base64::engine::general_purpose::STANDARD.encode(b"hello");
        assert!(decode_png_base64(&b64).unwrap_err().contains("PNG"));
    }

    #[test]
    fn resolve_save_dir_prefers_configured_non_empty_path() {
        let data = Path::new("C:/data");
        assert_eq!(
            resolve_save_dir(data, "  "),
            Path::new("C:/data/Screenshots")
        );
        assert_eq!(resolve_save_dir(data, "D:/shots"), Path::new("D:/shots"));
    }

    #[test]
    fn unique_png_path_avoids_overwriting() {
        let dir = std::env::temp_dir().join(format!("kira-shot-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let first = unique_png_path(&dir, "stem");
        assert_eq!(first.file_name().unwrap(), "stem.png");
        std::fs::write(&first, b"x").unwrap();
        let second = unique_png_path(&dir, "stem");
        assert_eq!(second.file_name().unwrap(), "stem_2.png");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
