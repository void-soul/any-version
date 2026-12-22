//! 截图工具：全局热键 → 冻结屏幕 → 区域框选 / 窗口吸附 → 标注 → 复制 / 保存 / 贴图。
//!
//! - 会话：抓屏结果（每显示器一张 PNG + 可吸附窗口矩形）保存在进程内，
//!   浮层窗口通过二进制 IPC 取图（`screenshot_frame`）。
//! - 浮层：每显示器一个 `screenshot-overlay-<n>` 窗口；贴图窗 `screenshot-pin-<id>`。
//! - 前端合成后的 PNG（base64）交由这里写剪贴板 / 保存 / 创建贴图。
//! - 历史：复制 / 保存 / 贴图成功后把 PNG 副本记入 `history`，供模块页浏览与复用。
pub mod capture;
pub mod history;
pub mod image_io;
pub mod longshot;
mod longshot_input;
mod longshot_stitch;
mod longshot_window;
pub mod mf;
pub mod ocr;
pub mod ocr_offline;
mod ocr_pp;
pub mod pin_commands;
pub mod pin_edit;
pub mod pin_layout;
pub mod pin_menu;
pub mod qr;
pub mod record;
mod record_codec;
pub mod record_export;
pub mod wgc;
pub mod windows;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use capture::{MonitorInfo, WindowRect};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionInfo {
    pub monitors: Vec<MonitorInfo>,
    pub windows: Vec<WindowRect>,
}

struct Session {
    info: SessionInfo,
    frames: Vec<Vec<u8>>,
    /// 创建浮层前的前台窗口句柄（0 表示未取到）。
    foreground: isize,
    /// 本次抓屏开始时间（距热键触发只有毫秒级间隔），用于统计端到端耗时。
    started_at: Instant,
    /// 会话数据写入内存的时间，浮层在此之后才能取到帧。
    stored_at: Instant,
}

static SESSION: Mutex<Option<Session>> = Mutex::new(None);
static CAPTURING: AtomicBool = AtomicBool::new(false);

fn lock_session() -> std::sync::MutexGuard<'static, Option<Session>> {
    SESSION.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) fn data_dir() -> PathBuf {
    crate::commands::config::get_data_dir()
}

/// 会话中的显示器信息（长截图/录制校验区域用）。
pub(crate) fn session_monitors() -> Option<Vec<MonitorInfo>> {
    lock_session().as_ref().map(|s| s.info.monitors.clone())
}

/// 会话记录的前台窗口句柄（录制结束后尝试还焦）。
pub(crate) fn session_foreground() -> isize {
    lock_session().as_ref().map(|s| s.foreground).unwrap_or(0)
}

/// 仅清空会话状态（调用方负责销毁浮层）。
pub(crate) fn clear_session() {
    lock_session().take();
}

/// 会话是否仍有效（长截图过程中用户取消/关闭浮层时变为 false）。
pub(crate) fn session_alive() -> bool {
    lock_session().is_some()
}

/// 浮层被外部关闭（如 Alt+F4）时清理会话并关闭其余浮层，避免热键被残留会话卡死。
pub(crate) fn handle_overlay_destroyed(app: &AppHandle, label: &str) {
    if windows::consume_intentional(label) || lock_session().is_none() {
        return;
    }
    crate::exit_log::exit_log(&format!(
        "[截图] 浮层被外部关闭 label={label}，清理截图会话"
    ));
    lock_session().take();
    record::abort_if_active();
    record_export::clear_session();
    let app_for_cleanup = app.clone();
    let _ = app.run_on_main_thread(move || {
        windows::destroy_record_frame_on_main(&app_for_cleanup);
        windows::destroy_record_bar_on_main(&app_for_cleanup);
        for other in windows::overlay_labels(&app_for_cleanup) {
            windows::destroy_window(&app_for_cleanup, &other);
        }
    });
}

/// 热键 / 托盘入口：抓屏并创建各显示器浮层。
/// 已有会话时：浮层仍在则重新置顶聚焦；浮层已消失（残留会话）则清理后重新抓屏。
pub async fn start_capture(app: AppHandle) -> Result<(), String> {
    if record::recording_active() {
        crate::exit_log::exit_log("[截图] 录制进行中，忽略新的截图热键");
        return Ok(());
    }
    if lock_session().is_some() {
        if windows::has_overlays(&app) {
            match windows::focus_overlays(&app) {
                Ok(()) => {
                    crate::exit_log::exit_log("[截图] 已有浮层，重新置顶聚焦");
                    return Ok(());
                }
                Err(err) => {
                    crate::exit_log::exit_log(&format!("[截图] 聚焦已有浮层失败，重新抓屏: {err}"));
                }
            }
        } else {
            crate::exit_log::exit_log("[截图] 检测到残留会话但无浮层窗口，清理后重新抓屏");
        }
        lock_session().take();
        record_export::clear_session();
        windows::destroy_all_overlays(&app);
    }
    if CAPTURING.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    crate::exit_log::exit_log("[截图] 开始抓屏");
    let result = start_capture_inner(app).await;
    CAPTURING.store(false, Ordering::SeqCst);
    if let Err(err) = &result {
        crate::exit_log::exit_log(&format!("[截图] 抓屏失败: {err}"));
    }
    result
}

async fn start_capture_inner(app: AppHandle) -> Result<(), String> {
    let started = Instant::now();
    let foreground = capture::foreground_window();
    let monitors_for_overlay = capture::list_monitors()?;
    let capture_arg = monitors_for_overlay.clone();
    // 抓屏（WGC + PNG）在阻塞线程执行；同时主线程创建并加载隐藏浮层，两者并行。
    let capture_task =
        tauri::async_runtime::spawn_blocking(move || capture::capture_monitors(capture_arg));
    let mut overlay_err: Option<String> = None;
    for monitor in &monitors_for_overlay {
        if let Err(err) = windows::create_overlay(&app, monitor) {
            overlay_err = Some(err);
            break;
        }
    }
    let overlay_ms = started.elapsed().as_millis();
    let capture_result = capture_task
        .await
        .map_err(|e| format!("抓屏任务失败: {e}"))?;
    let capture_ready_ms = started.elapsed().as_millis();
    if let Some(err) = overlay_err {
        windows::destroy_all_overlays(&app);
        return Err(err);
    }
    let (monitors, frames, window_rects) = match capture_result {
        Ok(value) => value,
        Err(err) => {
            windows::destroy_all_overlays(&app);
            return Err(err);
        }
    };
    let indices: Vec<usize> = monitors.iter().map(|m| m.index).collect();
    let info = SessionInfo {
        monitors: monitors.clone(),
        windows: window_rects,
    };
    let stored_at = Instant::now();
    {
        let mut session = lock_session();
        *session = Some(Session {
            info,
            frames,
            foreground,
            started_at: started,
            stored_at,
        });
    }
    let show_started = Instant::now();
    if let Err(err) = windows::show_overlays(&app, &indices) {
        lock_session().take();
        windows::destroy_all_overlays(&app);
        return Err(err);
    }
    // 隐藏中的 WebView 定时器会被系统节流：显示后主动发事件让浮层立即取图，
    // 前端同时保留低频轮询与 visibilitychange 兜底。
    for label in windows::overlay_labels(&app) {
        let Some(win) = app.get_webview_window(&label) else {
            continue;
        };
        if let Err(err) = win.emit("screenshot-session-ready", ()) {
            crate::exit_log::exit_log(&format!("[截图] 通知浮层会话就绪失败 {label}: {err}"));
        }
    }
    crate::exit_log::exit_log(&format!(
        "[截图] 抓屏完成 monitors={} 浮层准备={}ms 抓屏等待={}ms 显示={}ms 总耗时={}ms",
        monitors.len(),
        overlay_ms,
        capture_ready_ms.saturating_sub(overlay_ms),
        show_started.elapsed().as_millis(),
        started.elapsed().as_millis()
    ));
    Ok(())
}

/// 浮层首帧绘制完成后上报端到端耗时（把「日志 3 秒、体感 10 秒」的差额拆开）。
#[tauri::command]
pub fn screenshot_overlay_ready(
    monitor: usize,
    page_ms: u64,
    fetch_ms: u64,
    decode_ms: u64,
) -> Result<(), String> {
    let times = {
        let guard = lock_session();
        match guard.as_ref() {
            Some(session) => Some((session.stored_at, session.started_at)),
            None => None,
        }
    };
    if let Some((stored_at, started_at)) = times {
        crate::exit_log::exit_log(&format!(
            "[截图] 浮层就绪 monitor={monitor} 页面={page_ms}ms 取图={fetch_ms}ms 解码={decode_ms}ms 距会话存储={}ms 距开始={}ms",
            stored_at.elapsed().as_millis(),
            started_at.elapsed().as_millis()
        ));
    }
    Ok(())
}

#[tauri::command]
pub async fn screenshot_start(app: AppHandle) -> Result<(), String> {
    crate::runtime_tasks::require_enabled("screenshot")?;
    start_capture(app).await
}

#[tauri::command]
pub fn screenshot_session_info() -> Result<SessionInfo, String> {
    let guard = lock_session();
    guard
        .as_ref()
        .map(|s| s.info.clone())
        .ok_or_else(|| "截图会话已结束".to_string())
}

#[tauri::command]
pub fn screenshot_frame(monitor: usize) -> Result<tauri::ipc::Response, String> {
    let guard = lock_session();
    let session = guard.as_ref().ok_or_else(|| "截图会话已结束".to_string())?;
    let png = session
        .frames
        .get(monitor)
        .ok_or_else(|| "显示器序号无效".to_string())?;
    Ok(tauri::ipc::Response::new(png.clone()))
}

/// 复制模式：`image`（默认，PNG + CF_DIB 写入剪贴板）或 `file`（写入文件副本并以 CF_HDROP 入剪贴板）。
fn parse_copy_mode(mode: Option<&str>) -> Result<&'static str, String> {
    match mode.unwrap_or("image").trim() {
        "image" => Ok("image"),
        "file" => Ok("file"),
        other => Err(format!("不支持的复制模式: {other}")),
    }
}

/// 把前端合成的 PNG 写入系统剪贴板（`mode` 区分复制图像/复制文件）；
/// 传入 `video` 时导出带标注的录像文件到剪贴板。
#[tauri::command]
pub async fn screenshot_copy(
    png_base64: String,
    video: Option<record_export::VideoExportRequest>,
    mode: Option<String>,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
        let copy_mode = parse_copy_mode(mode.as_deref())?;
        if let Some(request) = video {
            let overlay = image_io::decode_png_base64(&png_base64)?;
            record_export::export_to_clipboard(&overlay, &request)?;
            return Ok(());
        }
        let bytes = image_io::decode_png_base64(&png_base64)?;
        let data_dir = data_dir();
        match copy_mode {
            "image" => image_io::copy_png_to_clipboard(&bytes)?,
            _ => {
                let path = image_io::copy_png_file_to_clipboard(&data_dir, &bytes)?;
                crate::exit_log::exit_log(&format!(
                    "[截图] 复制文件到剪贴板 path={}",
                    path.to_string_lossy()
                ));
            }
        }
        if let Err(err) = history::record(&data_dir, &bytes, "copy", None) {
            crate::exit_log::exit_log(&format!("[截图] 记录复制历史失败: {err}"));
        }
        Ok(())
    })
    .await
    .map_err(|e| format!("复制任务失败: {e}"))?
}

/// 把前端合成的 PNG 保存到文件，返回最终路径；`target_path` 用于「另存为」，
/// 传入 `video` 时把带标注视频覆盖保存回录像文件。
#[tauri::command]
pub async fn screenshot_save(
    png_base64: String,
    video: Option<record_export::VideoExportRequest>,
    target_path: Option<String>,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || -> Result<String, String> {
        if let Some(request) = video {
            let overlay = image_io::decode_png_base64(&png_base64)?;
            return record_export::export_to_file(&overlay, &request);
        }
        let bytes = image_io::decode_png_base64(&png_base64)?;
        image_io::decode_png_to_rgba(&bytes)?;
        let data_dir = data_dir();
        let target = target_path
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty());
        let path = match target {
            Some(target) => image_io::save_png_to_path(&target, &bytes)?,
            None => {
                let configured = crate::commands::launcher::settings::get_settings()
                    .map(|s| s.screenshot_save_dir)
                    .unwrap_or_default();
                let dir = image_io::resolve_save_dir(&data_dir, &configured);
                image_io::save_png_file(&dir, &bytes)?
            }
        };
        if let Err(err) = history::record(&data_dir, &bytes, "save", Some(path.clone())) {
            crate::exit_log::exit_log(&format!("[截图] 记录保存历史失败: {err}"));
        }
        Ok(path)
    })
    .await
    .map_err(|e| format!("保存任务失败: {e}"))?
}

/// 关闭全部浮层并清理截图会话（不影响已创建的贴图）。
#[tauri::command]
pub async fn screenshot_cancel(app: AppHandle) -> Result<(), String> {
    clear_session();
    record::abort_if_active();
    record_export::clear_session();
    longshot_window::destroy_longshot_bar(&app);
    windows::destroy_record_frame(&app);
    windows::destroy_record_bar(&app);
    windows::destroy_all_overlays(&app);
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenshotOcrResult {
    pub text: String,
    /// 实际使用的引擎：`offline`（PP-OCRv6）或 `system`（Windows.Media.Ocr）；`mode=qr` 时为 `qr`。
    pub engine: String,
    /// 离线引擎不可用或失败时记录原因（已回退系统 OCR）。
    pub fallback: Option<String>,
    /// 识别到的二维码内容（仅 `mode=qr` 时填充，已去重保序）。
    #[serde(default)]
    pub qr_codes: Vec<String>,
}

/// 对 PNG 图片做 OCR 文字识别：默认优先离线 PP-OCRv6，失败/未安装时回退系统 OCR；
/// `mode=qr` 时只解析二维码内容（不启动 OCR 引擎）。
#[tauri::command]
pub async fn screenshot_ocr(
    png_base64: String,
    mode: Option<String>,
) -> Result<ScreenshotOcrResult, String> {
    crate::runtime_tasks::require_enabled("screenshot")?;
    let engine_pref = crate::commands::launcher::settings::get_settings()
        .map(|s| s.screenshot_ocr_engine)
        .unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || -> Result<ScreenshotOcrResult, String> {
        let bytes = image_io::decode_png_base64(&png_base64)?;
        if mode.as_deref() == Some("qr") {
            return qr::scan_qr_png(&bytes);
        }
        let mut fallback: Option<String> = None;
        if engine_pref != "system" {
            let started = Instant::now();
            match ocr_offline::recognize_png(&bytes) {
                Ok(text) => {
                    crate::exit_log::exit_log(&format!(
                        "[截图] OCR 完成 引擎=offline(PP-OCRv6) 耗时={}ms 文本长度={}",
                        started.elapsed().as_millis(),
                        text.chars().count()
                    ));
                    return Ok(ScreenshotOcrResult {
                        text,
                        engine: "offline".to_string(),
                        fallback: None,
                        qr_codes: Vec::new(),
                    });
                }
                Err(err) => {
                    crate::exit_log::exit_log(&format!(
                        "[截图] 离线 OCR 不可用，回退系统 OCR: {err}"
                    ));
                    fallback = Some(err);
                }
            }
        }
        let started = Instant::now();
        let text = ocr::recognize_png(&bytes).map_err(|system_err| match fallback.as_deref() {
            Some(offline_err) => {
                format!("离线 OCR 失败（{offline_err}）；系统 OCR 也失败（{system_err}）")
            }
            None => system_err,
        })?;
        crate::exit_log::exit_log(&format!(
            "[截图] OCR 完成 引擎=system 耗时={}ms 文本长度={}",
            started.elapsed().as_millis(),
            text.chars().count()
        ));
        Ok(ScreenshotOcrResult {
            text,
            engine: "system".to_string(),
            fallback,
            qr_codes: Vec::new(),
        })
    })
    .await
    .map_err(|e| format!("文字识别任务失败: {e}"))?
}

#[tauri::command]
pub fn screenshot_history_list() -> Result<Vec<history::HistoryEntry>, String> {
    Ok(history::list(&data_dir()))
}

#[tauri::command]
pub fn screenshot_history_image(id: String) -> Result<tauri::ipc::Response, String> {
    let bytes = history::read_image(&data_dir(), &id)?;
    Ok(tauri::ipc::Response::new(bytes))
}

#[tauri::command]
pub async fn screenshot_history_copy(id: String, mode: Option<String>) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
        let copy_mode = parse_copy_mode(mode.as_deref())?;
        let data_dir = data_dir();
        let bytes = history::read_image(&data_dir, &id)?;
        match copy_mode {
            "image" => image_io::copy_png_to_clipboard(&bytes),
            _ => image_io::copy_png_file_to_clipboard(&data_dir, &bytes).map(|_| ()),
        }
    })
    .await
    .map_err(|e| format!("复制任务失败: {e}"))?
}

#[tauri::command]
pub async fn screenshot_history_reveal(id: String) -> Result<(), String> {
    let path = history::reveal_path(&data_dir(), &id)?;
    crate::commands::launcher::commands::launcher_reveal_file(path.to_string_lossy().to_string())
        .await
}

#[tauri::command]
pub async fn screenshot_history_delete(id: String) -> Result<(), String> {
    history::remove(&data_dir(), &id)
}

#[tauri::command]
pub async fn screenshot_history_clear() -> Result<(), String> {
    history::clear(&data_dir())
}

#[cfg(test)]
mod tests {
    use super::parse_copy_mode;

    #[test]
    fn copy_mode_defaults_to_image_and_rejects_unknown() {
        assert_eq!(parse_copy_mode(None).unwrap(), "image");
        assert_eq!(parse_copy_mode(Some(" image ")).unwrap(), "image");
        assert_eq!(parse_copy_mode(Some("file")).unwrap(), "file");
        assert!(parse_copy_mode(Some("other")).is_err());
    }
}
