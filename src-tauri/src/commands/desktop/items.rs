//! 桌面项枚举、打开与在资源管理器中定位。
//!
//! 只读取用户桌面与公共桌面目录并把结果返回给前端容器，不移动/重命名/删除任何文件。
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use super::models::DesktopItem;

const ATTR_HIDDEN: u32 = 0x2;
const ATTR_SYSTEM: u32 = 0x4;

/// 需要过滤的系统文件名（不区分大小写）。
pub fn is_ignored_name(name: &str) -> bool {
    name.eq_ignore_ascii_case("desktop.ini") || name.eq_ignore_ascii_case("thumbs.db")
}

fn file_attributes(meta: &std::fs::Metadata) -> u32 {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes()
    }
    #[cfg(not(windows))]
    {
        let _ = meta;
        0
    }
}

pub fn classify_kind(path: &Path, is_dir: bool) -> &'static str {
    if is_dir {
        return "folder";
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if ext == "lnk" || ext == "url" {
        "shortcut"
    } else {
        "file"
    }
}

fn kind_rank(kind: &str) -> u8 {
    match kind {
        "folder" => 0,
        "shortcut" => 1,
        _ => 2,
    }
}

pub fn sort_items(items: &mut [DesktopItem]) {
    items.sort_by(|a, b| {
        kind_rank(&a.kind)
            .cmp(&kind_rank(&b.kind))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.path.cmp(&b.path))
    });
}

fn collect_from_dir(dir: &Path, source: &str, out: &mut Vec<DesktopItem>) {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.is_empty() || is_ignored_name(&name) {
            continue;
        }
        let path = entry.path();
        let meta = match entry.metadata() {
            Ok(meta) => meta,
            Err(_) => continue,
        };
        let attrs = file_attributes(&meta);
        if attrs & (ATTR_HIDDEN | ATTR_SYSTEM) != 0 {
            continue;
        }
        let is_dir = meta.is_dir();
        let kind = classify_kind(&path, is_dir);
        let modified_ms = meta
            .modified()
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        out.push(DesktopItem {
            path: path.to_string_lossy().to_string(),
            name,
            kind: kind.to_string(),
            source: source.to_string(),
            modified_ms,
            size: if is_dir { 0 } else { meta.len() },
        });
    }
}

/// 从给定目录列表收集桌面项并排序（便于单测注入临时目录）。
pub fn collect_from_dirs(dirs: &[(PathBuf, &'static str)]) -> Vec<DesktopItem> {
    let mut items = Vec::new();
    for (dir, source) in dirs {
        collect_from_dir(dir, source, &mut items);
    }
    sort_items(&mut items);
    items
}

#[cfg(windows)]
fn known_desktop_dir() -> Option<PathBuf> {
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::UI::Shell::{FOLDERID_Desktop, SHGetKnownFolderPath};
    unsafe {
        let mut ptr: *mut u16 = std::ptr::null_mut();
        let hr = SHGetKnownFolderPath(&FOLDERID_Desktop, 0, std::ptr::null_mut(), &mut ptr);
        if hr < 0 || ptr.is_null() {
            return None;
        }
        let mut len = 0usize;
        while *ptr.add(len) != 0 {
            len += 1;
        }
        let path = String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len));
        CoTaskMemFree(ptr as _);
        if path.is_empty() {
            None
        } else {
            Some(PathBuf::from(path))
        }
    }
}

#[cfg(not(windows))]
fn known_desktop_dir() -> Option<PathBuf> {
    None
}

fn env_desktop_dir() -> Option<PathBuf> {
    let profile = std::env::var_os("USERPROFILE")?;
    if profile.is_empty() {
        return None;
    }
    Some(PathBuf::from(profile).join("Desktop"))
}

/// 用户桌面目录（优先系统已知文件夹，失败回退 `%USERPROFILE%\Desktop`）。
pub fn user_desktop_dir() -> Option<PathBuf> {
    known_desktop_dir()
        .filter(|p| p.exists())
        .or_else(|| env_desktop_dir().filter(|p| p.exists()))
}

/// 公共桌面目录 `%PUBLIC%\Desktop`。
pub fn public_desktop_dir() -> Option<PathBuf> {
    let public = std::env::var_os("PUBLIC")?;
    if public.is_empty() {
        return None;
    }
    let dir = PathBuf::from(public).join("Desktop");
    if dir.exists() {
        Some(dir)
    } else {
        None
    }
}

pub fn desktop_dirs() -> Vec<(PathBuf, &'static str)> {
    let mut dirs = Vec::new();
    if let Some(dir) = user_desktop_dir() {
        dirs.push((dir, "user"));
    }
    if let Some(dir) = public_desktop_dir() {
        let dup = dirs
            .first()
            .is_some_and(|(user, _)| paths_equal(user, &dir));
        if !dup {
            dirs.push((dir, "public"));
        }
    }
    dirs
}

fn paths_equal(a: &Path, b: &Path) -> bool {
    a.to_string_lossy()
        .eq_ignore_ascii_case(&b.to_string_lossy())
}

pub fn collect_items() -> Vec<DesktopItem> {
    let dirs = desktop_dirs();
    collect_from_dirs(&dirs)
}

#[tauri::command]
pub fn desktop_list_items() -> Result<Vec<DesktopItem>, String> {
    Ok(collect_items())
}

#[tauri::command]
pub fn desktop_open_item(path: String) -> Result<(), String> {
    let p = Path::new(&path);
    if path.trim().is_empty() || !p.exists() {
        return Err(format!("桌面项不存在：{path}"));
    }
    crate::commands::launcher::windows::shell_execute("open", &path, "", None)
}

#[tauri::command]
pub fn desktop_open_desktop_dir() -> Result<(), String> {
    let dir = user_desktop_dir().ok_or_else(|| "未找到桌面目录".to_string())?;
    crate::commands::launcher::windows::shell_execute("open", &dir.to_string_lossy(), "", None)
}

#[tauri::command]
pub fn desktop_reveal_item(path: String) -> Result<(), String> {
    let p = Path::new(&path);
    if path.trim().is_empty() || !p.exists() {
        return Err(format!("桌面项不存在：{path}"));
    }
    let canonical = p
        .canonicalize()
        .map(|c| c.to_string_lossy().to_string())
        .unwrap_or_else(|_| path.clone());
    #[cfg(windows)]
    {
        use crate::commands::launcher::windows::CommandExtDetached;
        use std::os::windows::process::CommandExt;
        let param = format!("/select,{}", canonical);
        std::process::Command::new("explorer.exe")
            .raw_arg(param)
            .creation_flags_detached()
            .spawn()
            .map_err(|e| format!("打开资源管理器失败: {e}"))?;
    }
    #[cfg(not(windows))]
    {
        let parent = p
            .parent()
            .map(|d| d.to_path_buf())
            .unwrap_or_else(|| p.to_path_buf());
        std::process::Command::new("xdg-open")
            .arg(parent)
            .spawn()
            .map_err(|e| format!("打开资源管理器失败: {e}"))?;
    }
    Ok(())
}
