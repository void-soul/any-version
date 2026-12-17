//! 贴图相关命令：创建贴图窗口、取图、关闭、右键菜单、打开编辑窗口与回写贴图内容。
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use tauri::{AppHandle, Emitter, Manager};

use super::pin_menu::PinMenuLabels;
use super::windows::pin_label;
use super::{data_dir, history, image_io, pin_edit, pin_layout, pin_menu, windows};

#[derive(Clone)]
enum PinEntry {
    Image {
        png: Vec<u8>,
        width: u32,
        height: u32,
    },
    /// 录制媒体贴图：仅保存文件路径，窗口取图时按需读盘。
    Media { path: PathBuf },
}

static PINS: Mutex<Option<HashMap<u64, PinEntry>>> = Mutex::new(None);
static PIN_SEQ: AtomicU64 = AtomicU64::new(1);

fn with_pins<R>(f: impl FnOnce(&mut HashMap<u64, PinEntry>) -> R) -> R {
    let mut guard = PINS.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(HashMap::new))
}

/// 贴图窗口被外部关闭时移除贴图数据。
pub(super) fn handle_pin_destroyed(id: u64) {
    with_pins(|map| map.remove(&id));
}

/// 注册仅供读取的录制媒体条目（截图浮层回放录像用），返回条目 id。
pub(super) fn register_media_entry(path: &str) -> u64 {
    let id = PIN_SEQ.fetch_add(1, Ordering::SeqCst);
    with_pins(|map| {
        map.insert(
            id,
            PinEntry::Media {
                path: PathBuf::from(path),
            },
        );
    });
    id
}

/// 移除录制媒体条目（结束录像编辑 / 开始新录制时释放）。
pub(super) fn remove_media_entry(id: u64) {
    with_pins(|map| map.remove(&id));
}

/// 录制保存成功后：销毁选区框，在选区位置创建自动播放的媒体贴图；
/// 创建成功关闭录制控制条，失败保留控制条（仍显示已保存结果）。
pub(super) fn finish_recording_pin(
    app: &AppHandle,
    path: &str,
    format: &str,
    region: (i32, i32, u32, u32),
) {
    windows::destroy_record_frame(app);
    let (x, y, width, height) = region;
    let center_x = x.saturating_add(width as i32 / 2);
    let center_y = y.saturating_add(height as i32 / 2);
    let (work, _) = pin_edit::monitor_metrics_at(app, center_x, center_y);
    let placement = pin_layout::fit_selection_pin(x, y, width, height, width, height, work);
    let id = PIN_SEQ.fetch_add(1, Ordering::SeqCst);
    with_pins(|map| {
        map.insert(
            id,
            PinEntry::Media {
                path: PathBuf::from(path),
            },
        );
    });
    match windows::create_pin(
        app,
        id,
        placement.x,
        placement.y,
        placement.width,
        placement.height,
        Some(format.to_string()),
    ) {
        Ok(()) => windows::destroy_record_bar(app),
        Err(err) => {
            with_pins(|map| map.remove(&id));
            crate::exit_log::exit_log(&format!("[截图] 创建录制贴图失败: {err}"));
        }
    }
}

/// 在资源管理器中定位媒体贴图对应的录制文件。
pub(super) fn reveal_pin_folder(id: u64) {
    let path = with_pins(|map| match map.get(&id) {
        Some(PinEntry::Media { path }) => Some(path.to_string_lossy().to_string()),
        _ => None,
    });
    let Some(path) = path else {
        return;
    };
    tauri::async_runtime::spawn(async move {
        if let Err(err) = crate::commands::launcher::commands::launcher_reveal_file(path).await {
            crate::exit_log::exit_log(&format!("[截图] 打开录制文件位置失败: {err}"));
        }
    });
}

/// 创建贴图窗口（位置与尺寸为物理像素），返回贴图 id。
#[tauri::command]
pub async fn screenshot_pin(
    app: AppHandle,
    png_base64: String,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
) -> Result<u64, String> {
    let bytes = image_io::decode_png_base64(&png_base64)?;
    let rgba = image_io::decode_png_to_rgba(&bytes)?;
    let (natural_w, natural_h) = (rgba.width(), rgba.height());
    let center_x = x.saturating_add(width as i32 / 2);
    let center_y = y.saturating_add(height as i32 / 2);
    let (work, _) = pin_edit::monitor_metrics_at(&app, center_x, center_y);
    let placement = pin_layout::fit_selection_pin(x, y, width, height, natural_w, natural_h, work);
    let id = PIN_SEQ.fetch_add(1, Ordering::SeqCst);
    with_pins(|map| {
        map.insert(
            id,
            PinEntry::Image {
                png: bytes.clone(),
                width: natural_w,
                height: natural_h,
            },
        )
    });
    if let Err(err) = windows::create_pin(
        &app,
        id,
        placement.x,
        placement.y,
        placement.width,
        placement.height,
        None,
    ) {
        with_pins(|map| map.remove(&id));
        return Err(err);
    }
    if let Err(err) = history::record(&data_dir(), &bytes, "pin", None) {
        crate::exit_log::exit_log(&format!("[截图] 记录贴图历史失败: {err}"));
    }
    Ok(id)
}

#[tauri::command]
pub fn screenshot_pin_frame(id: u64) -> Result<tauri::ipc::Response, String> {
    let entry = with_pins(|map| map.get(&id).cloned());
    match entry {
        Some(PinEntry::Image { png, .. }) => Ok(tauri::ipc::Response::new(png)),
        Some(PinEntry::Media { path }) => {
            let bytes = std::fs::read(&path).map_err(|e| format!("读取录制文件失败: {e}"))?;
            Ok(tauri::ipc::Response::new(bytes))
        }
        None => Err("贴图不存在".to_string()),
    }
}

#[tauri::command]
pub async fn screenshot_close_pin(app: AppHandle, id: u64) -> Result<(), String> {
    windows::destroy_window(&app, &pin_label(id));
    with_pins(|map| map.remove(&id));
    Ok(())
}

/// 从历史记录创建贴图，初始尺寸按工作区等比适配并围绕光标居中。
#[tauri::command]
pub async fn screenshot_history_pin(app: AppHandle, id: String) -> Result<u64, String> {
    let png = history::read_image(&data_dir(), &id)?;
    let rgba = image_io::decode_png_to_rgba(&png)?;
    let (natural_w, natural_h) = (rgba.width(), rgba.height());
    let (cursor_x, cursor_y) = pin_edit::cursor_position();
    let (work, _) = pin_edit::monitor_metrics_at(&app, cursor_x, cursor_y);
    let placement = pin_layout::fit_preview(natural_w, natural_h, work, cursor_x, cursor_y);
    let pin_id = PIN_SEQ.fetch_add(1, Ordering::SeqCst);
    with_pins(|map| {
        map.insert(
            pin_id,
            PinEntry::Image {
                png,
                width: natural_w,
                height: natural_h,
            },
        )
    });
    if let Err(err) = windows::create_pin(
        &app,
        pin_id,
        placement.x,
        placement.y,
        placement.width,
        placement.height,
        None,
    ) {
        with_pins(|map| map.remove(&pin_id));
        return Err(err);
    }
    Ok(pin_id)
}

/// 在贴图窗口上弹出系统右键菜单（文案由前端按当前语言传入）。
#[tauri::command]
pub async fn screenshot_pin_menu(
    app: AppHandle,
    id: u64,
    labels: PinMenuLabels,
    invert: bool,
    opacity: u32,
) -> Result<(), String> {
    let win = app
        .get_webview_window(&pin_label(id))
        .ok_or_else(|| "贴图不存在".to_string())?;
    let is_media = with_pins(|map| matches!(map.get(&id), Some(PinEntry::Media { .. })));
    if is_media {
        pin_menu::popup_media_pin_menu(&app, &win, &labels)
    } else {
        pin_menu::popup_pin_menu(&app, &win, &labels, invert, opacity)
    }
}

/// 打开贴图编辑窗口（同一贴图已有编辑窗口时直接聚焦）。
#[tauri::command]
pub async fn screenshot_pin_edit(app: AppHandle, id: u64, invert: bool) -> Result<(), String> {
    let dims = with_pins(|map| match map.get(&id) {
        Some(PinEntry::Image { width, height, .. }) => Ok(Some((*width, *height))),
        Some(PinEntry::Media { .. }) => Err("录制贴图不支持编辑".to_string()),
        None => Ok(None),
    })?;
    let Some((width, height)) = dims else {
        return Err("贴图不存在".to_string());
    };
    pin_edit::open_pin_edit(&app, id, invert, width, height)
}

/// 用编辑结果替换贴图内容，并通知原贴图窗口重新取图。
#[tauri::command]
pub async fn screenshot_pin_update(
    app: AppHandle,
    id: u64,
    png_base64: String,
) -> Result<(), String> {
    let bytes = image_io::decode_png_base64(&png_base64)?;
    let rgba = image_io::decode_png_to_rgba(&bytes)?;
    let (width, height) = (rgba.width(), rgba.height());
    with_pins(|map| match map.get_mut(&id) {
        Some(PinEntry::Image {
            png,
            width: w,
            height: h,
        }) => {
            *png = bytes.clone();
            *w = width;
            *h = height;
            Ok(())
        }
        Some(PinEntry::Media { .. }) => Err("录制贴图不支持编辑".to_string()),
        None => Err("贴图不存在".to_string()),
    })?;
    if let Err(err) = history::record(&data_dir(), &bytes, "pin", None) {
        crate::exit_log::exit_log(&format!("[截图] 记录贴图编辑历史失败: {err}"));
    }
    let label = pin_label(id);
    if let Err(err) = app.emit_to(label.as_str(), "screenshot-pin-updated", ()) {
        crate::exit_log::exit_log(&format!("[截图] 通知贴图更新失败 {label}: {err}"));
    }
    Ok(())
}
