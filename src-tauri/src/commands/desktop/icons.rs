//! 桌面项图标提取与内存缓存（按路径 + 修改时间失效）。
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::UNIX_EPOCH;

use super::models::ItemIcon;

struct CachedIcon {
    mtime_ms: u64,
    icon: Option<String>,
}

const MAX_CACHE_ENTRIES: usize = 512;

static ICON_CACHE: Mutex<Option<HashMap<String, CachedIcon>>> = Mutex::new(None);

fn file_mtime_ms(path: &str) -> u64 {
    std::fs::metadata(path)
        .ok()
        .and_then(|meta| meta.modified().ok())
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// 带缓存的图标提取：相同路径与 mtime 命中缓存，不重复调用系统图标接口。
pub fn icon_for_path_with(
    path: &str,
    mtime_ms: u64,
    extract: impl FnOnce() -> Option<String>,
) -> Option<String> {
    let key = path.to_lowercase();
    {
        let guard = ICON_CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(cache) = guard.as_ref() {
            if let Some(entry) = cache.get(&key) {
                if entry.mtime_ms == mtime_ms {
                    return entry.icon.clone();
                }
            }
        }
    }
    let icon = extract();
    {
        let mut guard = ICON_CACHE.lock().unwrap_or_else(|e| e.into_inner());
        let cache = guard.get_or_insert_with(HashMap::new);
        if cache.len() >= MAX_CACHE_ENTRIES {
            cache.clear();
        }
        cache.insert(
            key,
            CachedIcon {
                mtime_ms,
                icon: icon.clone(),
            },
        );
    }
    icon
}

pub fn cached_icon(path: &str) -> Option<String> {
    let mtime = file_mtime_ms(path);
    icon_for_path_with(path, mtime, || {
        crate::commands::launcher::windows::extract_file_icon(path)
    })
}

#[tauri::command]
pub fn desktop_get_item_icons(paths: Vec<String>) -> Vec<ItemIcon> {
    paths
        .into_iter()
        .map(|path| {
            let icon = if path.is_empty() || !std::path::Path::new(&path).exists() {
                None
            } else {
                cached_icon(&path)
            };
            ItemIcon { path, icon }
        })
        .collect()
}
