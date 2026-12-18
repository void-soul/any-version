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

/// 另存为：把 PNG 写到用户指定路径（无 `.png` 扩展名时补上），目录不存在则创建，允许覆盖。
pub fn save_png_to_path(target: &str, bytes: &[u8]) -> Result<String, String> {
    let trimmed = target.trim();
    if trimmed.is_empty() {
        return Err("保存路径不能为空".to_string());
    }
    let mut path = PathBuf::from(trimmed);
    let has_png_ext = path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("png"));
    if !has_png_ext {
        let mut name = path.into_os_string();
        name.push(".png");
        path = PathBuf::from(name);
    }
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        std::fs::create_dir_all(parent).map_err(|e| format!("创建保存目录失败: {e}"))?;
    }
    std::fs::write(&path, bytes).map_err(|e| format!("保存截图失败: {e}"))?;
    Ok(std::path::absolute(&path)
        .unwrap_or(path)
        .to_string_lossy()
        .to_string())
}

/// Windows 剪贴板文件名格式 ID（CF_HDROP）。
const CF_HDROP: u32 = 15;

/// 构造单文件 CF_HDROP 数据：20 字节 DROPFILES 头 + UTF-16LE 双重零结尾路径。
pub(crate) fn hdrop_bytes(path: &Path) -> Vec<u8> {
    let mut bytes = vec![0u8; 20];
    bytes[0..4].copy_from_slice(&20u32.to_le_bytes());
    bytes[16..20].copy_from_slice(&1i32.to_le_bytes());
    #[cfg(windows)]
    let wide: Vec<u16> = {
        use std::os::windows::ffi::OsStrExt;
        path.as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .chain(std::iter::once(0))
            .collect()
    };
    #[cfg(not(windows))]
    let wide: Vec<u16> = path
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .chain(std::iter::once(0))
        .collect();
    for unit in wide {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    bytes
}

/// 文件剪贴板条目：CF_HDROP + Preferred DropEffect=1（DROPEFFECT_COPY，粘贴为复制而非剪切）。
fn file_clipboard_entries(path: &Path) -> Vec<(u32, Vec<u8>)> {
    let effect = crate::commands::clipboard::paste::register_format("Preferred DropEffect");
    vec![
        (CF_HDROP, hdrop_bytes(path)),
        (effect, 1u32.to_le_bytes().to_vec()),
    ]
}

/// 把单个文件写入系统剪贴板（CF_HDROP），可直接粘贴到聊天窗口或资源管理器。
pub(crate) fn write_file_to_clipboard(path: &Path) -> Result<(), String> {
    crate::commands::clipboard::paste::write_multi(&file_clipboard_entries(path))
}

/// 剪贴板「复制文件」临时目录：`<data_dir>/screenshot/clipboard`。
pub fn clipboard_image_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("screenshot").join("clipboard")
}

/// 在剪贴板临时目录写入一份 PNG 文件（用于「复制文件」），文件名唯一不覆盖旧文件。
pub fn write_png_copy_file(data_dir: &Path, png_bytes: &[u8]) -> Result<PathBuf, String> {
    decode_png_to_rgba(png_bytes)?;
    let dir = clipboard_image_dir(data_dir);
    std::fs::create_dir_all(&dir).map_err(|e| format!("创建剪贴板图片目录失败: {e}"))?;
    let stem = format!(
        "Screenshot_{}",
        chrono::Local::now().format("%Y-%m-%d_%H-%M-%S")
    );
    let path = unique_png_path(&dir, &stem);
    std::fs::write(&path, png_bytes).map_err(|e| format!("写入剪贴板图片失败: {e}"))?;
    Ok(std::path::absolute(&path).unwrap_or(path))
}

/// 把一份 PNG 写到临时目录后以文件形式（CF_HDROP）写入系统剪贴板，返回该文件路径。
pub fn copy_png_file_to_clipboard(data_dir: &Path, png_bytes: &[u8]) -> Result<PathBuf, String> {
    let path = write_png_copy_file(data_dir, png_bytes)?;
    write_file_to_clipboard(&path)?;
    Ok(path)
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

    #[test]
    fn hdrop_bytes_contains_double_null_terminated_wide_path() {
        let path = Path::new("C:\\tmp\\Screenshot.png");
        let bytes = hdrop_bytes(path);
        assert_eq!(&bytes[0..4], &20u32.to_le_bytes());
        assert_eq!(&bytes[16..20], &1i32.to_le_bytes());
        let units: Vec<u16> = bytes[20..]
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        assert_eq!(units.last(), Some(&0));
        assert_eq!(units[units.len() - 2], 0);
        let text: Vec<u16> = path.to_string_lossy().encode_utf16().collect();
        assert_eq!(&units[..text.len()], text.as_slice());
    }

    #[test]
    fn file_clipboard_entries_mark_copy_drop_effect() {
        let path = Path::new("C:\\tmp\\Screenshot.png");
        let entries = file_clipboard_entries(path);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].0, CF_HDROP);
        assert_eq!(entries[0].1, hdrop_bytes(path));
        assert_eq!(entries[1].1, 1u32.to_le_bytes().to_vec());
    }

    #[test]
    fn save_png_to_path_appends_extension_and_creates_parents() {
        let base = std::env::temp_dir().join(format!("kira-shot-saveas-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let png = crate::commands::screenshot::capture::encode_png(vec![255; 16], 2, 2).unwrap();
        let nested = base.join("nested").join("shot");
        let saved = save_png_to_path(&nested.to_string_lossy(), &png).unwrap();
        assert_eq!(Path::new(&saved), nested.with_extension("png"));
        assert_eq!(std::fs::read(&saved).unwrap(), png);

        let upper = base.join("UPPER.PNG");
        let saved_upper = save_png_to_path(&upper.to_string_lossy(), &png).unwrap();
        assert_eq!(Path::new(&saved_upper), upper);
        assert!(save_png_to_path("   ", &png).is_err());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn write_png_copy_file_uses_unique_names_under_clipboard_dir() {
        let base = std::env::temp_dir().join(format!("kira-shot-copyfile-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let png = crate::commands::screenshot::capture::encode_png(vec![255; 16], 2, 2).unwrap();
        let first = write_png_copy_file(&base, &png).unwrap();
        let second = write_png_copy_file(&base, &png).unwrap();
        assert_eq!(first.parent(), Some(clipboard_image_dir(&base).as_path()));
        assert_ne!(first, second);
        assert!(first.is_file() && second.is_file());
        assert!(write_png_copy_file(&base, b"not a png").is_err());
        let _ = std::fs::remove_dir_all(&base);
    }
}
