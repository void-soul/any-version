//! 截图历史：本地保存最近的截图副本与索引（`<data_dir>/screenshot/history`）。
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

const INDEX_FILE: &str = "history.json";
const MAX_ENTRIES: usize = 200;
static HISTORY_LOCK: Mutex<()> = Mutex::new(());
static ID_SEQ: AtomicU64 = AtomicU64::new(1);

/// 一条截图历史记录（camelCase 序列化给前端）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub id: String,
    pub width: u32,
    pub height: u32,
    pub bytes: u64,
    pub created_at: u64,
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saved_path: Option<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct HistoryIndex {
    #[serde(default)]
    entries: Vec<HistoryEntry>,
}

pub fn history_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("screenshot").join("history")
}

fn lock_history() -> std::sync::MutexGuard<'static, ()> {
    HISTORY_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

fn entry_file(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{id}.png"))
}

fn load_index(dir: &Path) -> Vec<HistoryEntry> {
    let Ok(bytes) = std::fs::read(dir.join(INDEX_FILE)) else {
        return Vec::new();
    };
    serde_json::from_slice::<HistoryIndex>(&bytes)
        .map(|index| index.entries)
        .unwrap_or_default()
}

fn save_index(dir: &Path, entries: &[HistoryEntry]) -> Result<(), String> {
    let index = HistoryIndex {
        entries: entries.to_vec(),
    };
    let json = serde_json::to_vec_pretty(&index).map_err(|e| format!("序列化截图历史失败: {e}"))?;
    crate::commands::foundation::atomic_write_file(&dir.join(INDEX_FILE), &json)
}

fn next_id(dir: &Path) -> String {
    loop {
        let millis = chrono::Utc::now().timestamp_millis().max(0) as u64;
        let seq = ID_SEQ.fetch_add(1, Ordering::SeqCst);
        let id = format!("{millis:x}-{seq:x}");
        if !entry_file(dir, &id).exists() {
            return id;
        }
    }
}

/// 列出仍然存在的历史记录（最新在前），顺便清理索引里缺文件的条目。
pub fn list(data_dir: &Path) -> Vec<HistoryEntry> {
    let _guard = lock_history();
    let dir = history_dir(data_dir);
    let entries = load_index(&dir);
    let existing: Vec<HistoryEntry> = entries
        .iter()
        .filter(|entry| valid_id(&entry.id) && entry_file(&dir, &entry.id).is_file())
        .cloned()
        .collect();
    if existing.len() != entries.len() {
        let _ = save_index(&dir, &existing);
    }
    existing
}

/// 记录一张截图历史（PNG 字节已校验可解码）。
pub fn record(
    data_dir: &Path,
    png: &[u8],
    source: &str,
    saved_path: Option<String>,
) -> Result<HistoryEntry, String> {
    record_with_limit(data_dir, png, source, saved_path, MAX_ENTRIES)
}

fn record_with_limit(
    data_dir: &Path,
    png: &[u8],
    source: &str,
    saved_path: Option<String>,
    max_entries: usize,
) -> Result<HistoryEntry, String> {
    let rgba = crate::commands::screenshot::image_io::decode_png_to_rgba(png)?;
    let dir = history_dir(data_dir);
    let _guard = lock_history();
    std::fs::create_dir_all(&dir).map_err(|e| format!("创建截图历史目录失败: {e}"))?;
    let id = next_id(&dir);
    let path = entry_file(&dir, &id);
    std::fs::write(&path, png).map_err(|e| format!("写入截图历史失败: {e}"))?;
    let entry = HistoryEntry {
        id: id.clone(),
        width: rgba.width(),
        height: rgba.height(),
        bytes: png.len() as u64,
        created_at: chrono::Utc::now().timestamp_millis().max(0) as u64,
        source: source.to_string(),
        saved_path,
    };
    let mut entries = load_index(&dir);
    entries.insert(0, entry.clone());
    let mut removed = Vec::new();
    while entries.len() > max_entries.max(1) {
        if let Some(old) = entries.pop() {
            removed.push(old.id);
        }
    }
    if let Err(err) = save_index(&dir, &entries) {
        let _ = std::fs::remove_file(&path);
        return Err(err);
    }
    for old_id in removed {
        let _ = std::fs::remove_file(entry_file(&dir, &old_id));
    }
    Ok(entry)
}

pub fn image_path(data_dir: &Path, id: &str) -> Result<PathBuf, String> {
    if !valid_id(id) {
        return Err("截图历史 id 无效".to_string());
    }
    let path = entry_file(&history_dir(data_dir), id);
    if !path.is_file() {
        return Err("截图历史不存在".to_string());
    }
    Ok(path)
}

pub fn read_image(data_dir: &Path, id: &str) -> Result<Vec<u8>, String> {
    let path = image_path(data_dir, id)?;
    std::fs::read(&path).map_err(|e| format!("读取截图历史失败: {e}"))
}

/// 定位目标：优先已保存到用户目录的文件（仍存在时），否则历史副本。
pub fn reveal_path(data_dir: &Path, id: &str) -> Result<PathBuf, String> {
    if valid_id(id) {
        let dir = history_dir(data_dir);
        if let Some(entry) = load_index(&dir).into_iter().find(|entry| entry.id == id) {
            if let Some(saved) = entry
                .saved_path
                .as_deref()
                .map(str::trim)
                .filter(|saved| !saved.is_empty())
            {
                let path = PathBuf::from(saved);
                if path.is_file() {
                    return Ok(path);
                }
            }
        }
    }
    image_path(data_dir, id)
}

pub fn remove(data_dir: &Path, id: &str) -> Result<(), String> {
    let _guard = lock_history();
    let dir = history_dir(data_dir);
    let mut entries = load_index(&dir);
    let Some(pos) = entries.iter().position(|entry| entry.id == id) else {
        return Err("截图历史不存在".to_string());
    };
    entries.remove(pos);
    if valid_id(id) {
        let _ = std::fs::remove_file(entry_file(&dir, id));
    }
    save_index(&dir, &entries)
}

pub fn clear(data_dir: &Path) -> Result<(), String> {
    let _guard = lock_history();
    let dir = history_dir(data_dir);
    let entries = load_index(&dir);
    for entry in entries {
        if valid_id(&entry.id) {
            let _ = std::fs::remove_file(entry_file(&dir, &entry.id));
        }
    }
    save_index(&dir, &[])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::screenshot::capture::encode_png;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "kira-shot-history-{}-{}-{}",
            tag,
            std::process::id(),
            ID_SEQ.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn png(width: u32, height: u32) -> Vec<u8> {
        encode_png(vec![200; (width * height * 4) as usize], width, height).unwrap()
    }

    #[test]
    fn records_lists_and_removes_entries() {
        let data = temp_dir("crud");
        let first = record(&data, &png(2, 2), "copy", None).unwrap();
        assert_eq!((first.width, first.height), (2, 2));
        assert_eq!(first.bytes, png(2, 2).len() as u64);
        assert_eq!(first.source, "copy");
        assert!(first.saved_path.is_none());

        let saved_file = data.join("saved-by-user.png");
        std::fs::create_dir_all(&data).unwrap();
        std::fs::write(&saved_file, png(2, 2)).unwrap();
        let second = record(
            &data,
            &png(3, 2),
            "save",
            Some(saved_file.to_string_lossy().to_string()),
        )
        .unwrap();
        assert_eq!((second.width, second.height), (3, 2));

        let entries = list(&data);
        assert_eq!(
            entries
                .iter()
                .map(|entry| entry.id.clone())
                .collect::<Vec<_>>(),
            vec![second.id.clone(), first.id.clone()]
        );
        assert_eq!(read_image(&data, &first.id).unwrap(), png(2, 2));
        assert_eq!(reveal_path(&data, &second.id).unwrap(), saved_file);
        assert_eq!(
            reveal_path(&data, &first.id).unwrap(),
            history_dir(&data).join(format!("{}.png", first.id))
        );

        remove(&data, &first.id).unwrap();
        assert!(!history_dir(&data)
            .join(format!("{}.png", first.id))
            .exists());
        assert_eq!(list(&data).len(), 1);
        assert!(remove(&data, &first.id).is_err());
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn trims_oldest_beyond_limit_and_deletes_their_files() {
        let data = temp_dir("trim");
        let mut ids = Vec::new();
        for _ in 0..4 {
            ids.push(
                record_with_limit(&data, &png(2, 2), "copy", None, 3)
                    .unwrap()
                    .id,
            );
        }
        let entries = list(&data);
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].id, ids[3]);
        assert!(!history_dir(&data).join(format!("{}.png", ids[0])).exists());
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn rejects_non_png_and_invalid_ids() {
        let data = temp_dir("bad");
        assert!(record(&data, b"not a png", "copy", None).is_err());
        assert!(list(&data).is_empty());
        assert!(image_path(&data, "../escape").is_err());
        assert!(remove(&data, "missing").is_err());
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn list_drops_entries_whose_file_is_missing() {
        let data = temp_dir("missing");
        let entry = record(&data, &png(2, 2), "pin", None).unwrap();
        std::fs::remove_file(history_dir(&data).join(format!("{}.png", entry.id))).unwrap();
        assert!(list(&data).is_empty());
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn clear_removes_all_files() {
        let data = temp_dir("clear");
        let first = record(&data, &png(2, 2), "copy", None).unwrap();
        let second = record(&data, &png(2, 2), "pin", None).unwrap();
        clear(&data).unwrap();
        assert!(list(&data).is_empty());
        assert!(!history_dir(&data)
            .join(format!("{}.png", first.id))
            .exists());
        assert!(!history_dir(&data)
            .join(format!("{}.png", second.id))
            .exists());
        let _ = std::fs::remove_dir_all(&data);
    }
}
