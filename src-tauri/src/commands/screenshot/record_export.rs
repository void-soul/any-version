//! 录屏结果导出：保存录制帧缓冲、在截图浮层内回放录像并导出带标注的视频。
//!
//! 录制结束时原始 RGBA 帧与输出参数暂存在这里；标注页复制 / 保存时传入透明标注 PNG
//! 与马赛克矩形，这里逐帧合成后重新编码（MP4 / GIF）：保存覆盖原录像文件，
//! 复制则把新文件以 `CF_HDROP` 写入剪贴板（可直接粘贴到聊天窗口或资源管理器）。
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::Instant;

use serde::{Deserialize, Serialize};

use super::record_codec::{
    blend_overlay, encode_media, pixelate_rgba, temp_annotated_path, unique_media_path,
};
use super::{image_io, pin_commands};

/// Windows 剪贴板文件名格式 ID（CF_HDROP）。
const CF_HDROP: u32 = 15;

static SESSION: Mutex<Option<StoredRecording>> = Mutex::new(None);
static EXPORTING: AtomicBool = AtomicBool::new(false);
static EXPORT_PROGRESS: AtomicU32 = AtomicU32::new(0);

/// 录制结束后的原始帧与输出参数（供浮层回放与导出复用）。
pub(super) struct StoredRecording {
    pub(super) frames: Vec<Vec<u8>>,
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) fps: u32,
    pub(super) format: String,
    pub(super) path: PathBuf,
    pub(super) media_id: u64,
}

/// 录像就绪事件载荷：发给截图浮层，进入录像标注编辑模式。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingReadyEvent {
    pub media_id: u64,
    pub format: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub frames: usize,
    pub path: String,
    pub limit_reached: bool,
}

/// 导出时由前端传入的马赛克区域（坐标为录像输出像素）。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoMosaic {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub block: u32,
}

/// 带标注视频导出请求：`png_base64` 参数中传透明标注 PNG，这里只携带马赛克列表。
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoExportRequest {
    #[serde(default)]
    pub mosaics: Vec<VideoMosaic>,
}

/// 录制编码完成后恢复浮层所需的上下文。
pub(super) struct FinishedRecording {
    pub(super) monitor: usize,
    pub(super) region: (i32, i32, u32, u32),
    pub(super) format: String,
    pub(super) output_width: u32,
    pub(super) output_height: u32,
    pub(super) fps: u32,
}

/// 编码成功：把原始帧交给导出会话，销毁录制条/选区框，恢复浮层并通知进入录像编辑模式。
pub(super) fn finish_saved(
    app: &tauri::AppHandle,
    finished: &FinishedRecording,
    path: String,
    limit_reached: bool,
    frames: Vec<Vec<u8>>,
) {
    let frame_count = frames.len();
    let media_id = pin_commands::register_media_entry(&path);
    store_session(StoredRecording {
        frames,
        width: finished.output_width,
        height: finished.output_height,
        fps: finished.fps,
        format: finished.format.clone(),
        path: PathBuf::from(&path),
        media_id,
    });
    super::windows::destroy_record_frame(app);
    super::windows::destroy_record_bar(app);
    let payload = RecordingReadyEvent {
        media_id,
        format: finished.format.clone(),
        width: finished.output_width,
        height: finished.output_height,
        fps: finished.fps,
        frames: frame_count,
        path: path.clone(),
        limit_reached,
    };
    match super::windows::resume_overlay_after_recording(app, finished.monitor) {
        Ok(Some(label)) => {
            use tauri::Emitter;
            if let Err(err) = app.emit_to(label.as_str(), "screenshot-record-ready", payload) {
                crate::exit_log::exit_log(&format!("[截图] 通知浮层录像就绪失败 {label}: {err}"));
                clear_session();
            }
        }
        Ok(None) => {
            crate::exit_log::exit_log("[截图] 录制完成但截图浮层已不存在，回退为媒体贴图");
            clear_session();
            pin_commands::finish_recording_pin(app, &path, &finished.format, finished.region);
        }
        Err(err) => {
            crate::exit_log::exit_log(&format!("[截图] 恢复截图浮层失败: {err}"));
            clear_session();
        }
    }
}

/// 取消 / 失败：销毁录制窗口，恢复截图浮层并让工具栏显示错误提示。
pub(super) fn restore_overlay(app: &tauri::AppHandle, monitor: usize, message: String) {
    super::windows::destroy_record_frame(app);
    super::windows::destroy_record_bar(app);
    match super::windows::resume_overlay_after_recording(app, monitor) {
        Ok(Some(label)) => {
            use tauri::Emitter;
            if let Err(err) = app.emit_to(label.as_str(), "screenshot-record-failed", message) {
                crate::exit_log::exit_log(&format!("[截图] 通知浮层录制结束失败 {label}: {err}"));
            }
        }
        Ok(None) => {}
        Err(err) => crate::exit_log::exit_log(&format!("[截图] 恢复截图浮层失败: {err}")),
    }
}

fn lock_session() -> std::sync::MutexGuard<'static, Option<StoredRecording>> {
    SESSION.lock().unwrap_or_else(|e| e.into_inner())
}

/// 保存新的录像会话（替换旧会话时顺带释放旧的媒体条目）。
pub(super) fn store_session(recording: StoredRecording) {
    let mut guard = lock_session();
    if let Some(old) = guard.take() {
        pin_commands::remove_media_entry(old.media_id);
    }
    *guard = Some(recording);
}

/// 释放录像会话与媒体条目（关闭浮层 / 开始新录制 / 浮层外部关闭时调用）。
pub(super) fn clear_session() {
    let old = lock_session().take();
    if let Some(old) = old {
        pin_commands::remove_media_entry(old.media_id);
    }
}

/// 导出状态快照：供 `screenshot_record_status` 轮询展示导出进度。
pub(super) fn export_state() -> (bool, f64) {
    (
        EXPORTING.load(Ordering::SeqCst),
        EXPORT_PROGRESS.load(Ordering::SeqCst) as f64 / 1000.0,
    )
}

struct ExportGuard;

impl ExportGuard {
    fn start() -> Self {
        EXPORT_PROGRESS.store(0, Ordering::SeqCst);
        EXPORTING.store(true, Ordering::SeqCst);
        ExportGuard
    }
}

impl Drop for ExportGuard {
    fn drop(&mut self) {
        EXPORTING.store(false, Ordering::SeqCst);
        EXPORT_PROGRESS.store(0, Ordering::SeqCst);
    }
}

enum ExportMode {
    Save,
    Clipboard,
}

fn hdrop_bytes(path: &Path) -> Vec<u8> {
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

fn write_file_to_clipboard(path: &Path) -> Result<(), String> {
    let bytes = hdrop_bytes(path);
    crate::commands::clipboard::paste::write_multi(&[(CF_HDROP, bytes)])
}

fn export(
    overlay_png: &[u8],
    request: &VideoExportRequest,
    mode: ExportMode,
) -> Result<String, String> {
    let overlay = image_io::decode_png_to_rgba(overlay_png)?;
    let session_guard = lock_session();
    let session = session_guard
        .as_ref()
        .ok_or_else(|| "没有可导出的录像".to_string())?;
    if overlay.width() != session.width || overlay.height() != session.height {
        return Err(format!(
            "标注图尺寸（{}×{}）与录像输出尺寸（{}×{}）不匹配",
            overlay.width(),
            overlay.height(),
            session.width,
            session.height
        ));
    }
    let _guard = ExportGuard::start();
    let started = Instant::now();
    let action = match &mode {
        ExportMode::Save => "save",
        ExportMode::Clipboard => "copy",
    };
    let target = match &mode {
        ExportMode::Save => {
            let temp = temp_annotated_path(&session.path);
            let _ = std::fs::remove_file(&temp);
            temp
        }
        ExportMode::Clipboard => {
            let dir = super::data_dir().join("screenshot").join("clipboard");
            std::fs::create_dir_all(&dir).map_err(|e| format!("创建剪贴板录像目录失败: {e}"))?;
            let stem = format!(
                "Recording_{}",
                chrono::Local::now().format("%Y-%m-%d_%H-%M-%S")
            );
            unique_media_path(&dir, &stem, &session.format)
        }
    };
    let frames = &session.frames;
    let width = session.width;
    let height = session.height;
    let pixels = width as usize * height as usize;
    let overlay_rgba = overlay.as_raw();
    let frame_count = frames.len();
    let mut next_frame = |index: usize| -> Result<Vec<u8>, String> {
        let mut frame = frames
            .get(index)
            .cloned()
            .ok_or_else(|| "录像帧序号越界".to_string())?;
        for mosaic in &request.mosaics {
            pixelate_rgba(&mut frame, width, height, mosaic);
        }
        blend_overlay(&mut frame, overlay_rgba, pixels);
        Ok(frame)
    };
    let mut on_frame = |done: usize, _total: usize| {
        let value = (done * 1000 / frame_count.max(1)).min(1000) as u32;
        EXPORT_PROGRESS.store(value, Ordering::SeqCst);
    };
    let encoded = encode_media(
        &target,
        &session.format,
        frame_count,
        width,
        height,
        session.fps,
        &mut next_frame,
        &mut on_frame,
    );
    if let Err(err) = encoded {
        let _ = std::fs::remove_file(&target);
        crate::exit_log::exit_log(&format!(
            "[截图] 录制导出失败 动作={action} format={} frames={frame_count} 错误={err}",
            session.format
        ));
        return Err(err);
    }
    EXPORT_PROGRESS.store(1000, Ordering::SeqCst);
    match mode {
        ExportMode::Save => {
            if let Err(err) = std::fs::rename(&target, &session.path) {
                let _ = std::fs::remove_file(&target);
                crate::exit_log::exit_log(&format!("[截图] 替换录像文件失败: {err}"));
                return Err(format!("保存带标注的视频失败: {err}"));
            }
            let saved = session.path.to_string_lossy().to_string();
            crate::exit_log::exit_log(&format!(
                "[截图] 录制导出成功 动作=save format={} frames={frame_count} 输出={saved} 耗时={}ms",
                session.format,
                started.elapsed().as_millis()
            ));
            Ok(saved)
        }
        ExportMode::Clipboard => {
            let absolute = std::path::absolute(&target).unwrap_or_else(|_| target.clone());
            write_file_to_clipboard(&absolute)?;
            let copied = absolute.to_string_lossy().to_string();
            crate::exit_log::exit_log(&format!(
                "[截图] 录制导出成功 动作=copy format={} frames={frame_count} 输出={copied} 耗时={}ms",
                session.format,
                started.elapsed().as_millis()
            ));
            Ok(copied)
        }
    }
}

/// 把带标注视频保存回原录像文件（编码临时文件后原子替换），返回最终路径。
pub(super) fn export_to_file(
    overlay_png: &[u8],
    request: &VideoExportRequest,
) -> Result<String, String> {
    export(overlay_png, request, ExportMode::Save)
}

/// 把带标注视频导出到剪贴板临时目录，并以文件形式（CF_HDROP）写入剪贴板。
pub(super) fn export_to_clipboard(
    overlay_png: &[u8],
    request: &VideoExportRequest,
) -> Result<String, String> {
    export(overlay_png, request, ExportMode::Clipboard)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hdrop_bytes_contains_double_null_terminated_wide_path() {
        let path = Path::new("C:\\tmp\\Recording.mp4");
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
}
