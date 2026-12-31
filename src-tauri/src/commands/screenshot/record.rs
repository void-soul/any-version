//! 区域录屏：WGC 逐帧抓取选区 → 内存缓冲 → 编码 MP4（Media Foundation）或 GIF。
//!
//! 录制线程按固定帧率抓帧（无新帧时复用上一帧），达到内存/时长上限自动停止并编码；
//! 前端控制条通过 `screenshot_record_status` 轮询进度与结果。录制期间截图浮层保留
//! 但隐藏为无交互状态，结束后重新显示并进入录像标注编辑模式（见 `record_export`）。
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::AppHandle;

use super::capture::MonitorInfo;
use super::record_codec::{encode_media, scale_rgba_nearest, unique_media_path};
use super::{record_export, windows};

#[path = "record_click.rs"]
mod record_click;

/// 录屏采样帧率。
const RECORD_FPS: u32 = 10;
/// 录制画面最大边长（超出时按整图缩放，控制内存与编码耗时）。
const MAX_RECORD_SIDE: u32 = 960;
/// 帧缓冲内存上限（达到后自动停止并编码）。
const MEMORY_BUDGET_BYTES: usize = 384 * 1024 * 1024;
/// 最长录制时长（秒）。
const MAX_DURATION_SECS: u64 = 60;

static REC_ACTIVE: AtomicBool = AtomicBool::new(false);
static REC_STOP: AtomicBool = AtomicBool::new(false);
static REC_CANCEL: AtomicBool = AtomicBool::new(false);
static REC_FRAMES: AtomicU32 = AtomicU32::new(0);
static REC_ELAPSED_MS: AtomicU64 = AtomicU64::new(0);
static REC_ENCODING: AtomicBool = AtomicBool::new(false);
static REC_PROGRESS: AtomicU32 = AtomicU32::new(0);
static REC_STATUS: Mutex<Option<StatusInner>> = Mutex::new(None);

struct StatusInner {
    format: String,
    result_path: Option<String>,
    error: Option<String>,
    limit_reached: bool,
}

/// 录制状态（前端控制条轮询）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingStatus {
    pub active: bool,
    pub frames: u32,
    pub elapsed_ms: u64,
    pub format: String,
    pub result_path: Option<String>,
    pub error: Option<String>,
    pub limit_reached: bool,
    /// 停止后正在编码。
    pub encoding: bool,
    /// 编码进度 0..1。
    pub progress: f64,
    /// 标注页正在导出带标注视频。
    pub exporting: bool,
    /// 导出进度 0..1。
    pub export_progress: f64,
}

struct ActiveGuard;
impl Drop for ActiveGuard {
    fn drop(&mut self) {
        REC_ACTIVE.store(false, Ordering::SeqCst);
        REC_ENCODING.store(false, Ordering::SeqCst);
    }
}

fn lock_status() -> std::sync::MutexGuard<'static, Option<StatusInner>> {
    REC_STATUS.lock().unwrap_or_else(|e| e.into_inner())
}

fn set_status(format: &str, result_path: Option<String>, error: Option<String>, limit: bool) {
    *lock_status() = Some(StatusInner {
        format: format.to_string(),
        result_path,
        error,
        limit_reached: limit,
    });
}

fn snapshot() -> RecordingStatus {
    let active = REC_ACTIVE.load(Ordering::SeqCst);
    let guard = lock_status();
    let inner = guard.as_ref();
    let (exporting, export_progress) = record_export::export_state();
    RecordingStatus {
        active,
        frames: REC_FRAMES.load(Ordering::SeqCst),
        elapsed_ms: REC_ELAPSED_MS.load(Ordering::SeqCst),
        format: inner.map(|s| s.format.clone()).unwrap_or_default(),
        result_path: inner.and_then(|s| s.result_path.clone()),
        error: inner.and_then(|s| s.error.clone()),
        limit_reached: inner.map(|s| s.limit_reached).unwrap_or(false),
        encoding: REC_ENCODING.load(Ordering::SeqCst),
        progress: REC_PROGRESS.load(Ordering::SeqCst) as f64 / 1000.0,
        exporting,
        export_progress,
    }
}

/// 是否有录制线程正在运行（录制 / 编码中，阻挡新的截图会话）。
pub(super) fn recording_active() -> bool {
    REC_ACTIVE.load(Ordering::SeqCst)
}

/// 请求中止正在进行的录制（浮层关闭 / 截图会话被清理时调用）。
pub(super) fn abort_if_active() {
    if REC_ACTIVE.load(Ordering::SeqCst) {
        REC_CANCEL.store(true, Ordering::SeqCst);
    }
}

/// 计算录制目标尺寸（限制最大边长并保证宽高为偶数，适配 H.264 编码）。
fn scaled_dims(width: u32, height: u32, max_side: u32) -> (u32, u32) {
    let longest = width.max(height).max(1);
    let (mut w, mut h) = if longest > max_side {
        let scale = max_side as f64 / longest as f64;
        (
            (width as f64 * scale).round().max(2.0) as u32,
            (height as f64 * scale).round().max(2.0) as u32,
        )
    } else {
        (width.max(2), height.max(2))
    };
    w &= !1;
    h &= !1;
    (w.max(2), h.max(2))
}

struct RecorderRequest {
    info: MonitorInfo,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    format: String,
    cursor: bool,
    click_effect: bool,
}

enum RecordOutcome {
    Cancelled,
    Saved {
        path: String,
        limit_reached: bool,
        frames: Vec<Vec<u8>>,
    },
}

/// 录制并按需编码；`Ok(Cancelled)` 表示用户取消丢弃。
fn run_recorder(req: &RecorderRequest) -> Result<RecordOutcome, String> {
    let (dw, dh) = scaled_dims(req.width, req.height, MAX_RECORD_SIDE);
    let interval = Duration::from_millis(1000 / RECORD_FPS as u64);
    let cap = super::wgc::WgcCapture::start_monitor(req.info.x, req.info.y, req.cursor)?;
    let click_overlay = if req.click_effect {
        Some(record_click::ClickOverlay::start())
    } else {
        None
    };
    let region = (req.x, req.y, req.width, req.height);
    let screen_region = (
        req.info.x + req.x as i32,
        req.info.y + req.y as i32,
        req.width,
        req.height,
    );
    let started = Instant::now();
    let max_frames = MAX_DURATION_SECS * RECORD_FPS as u64;
    let mut frames: Vec<Vec<u8>> = Vec::new();
    let mut last_frame: Option<Vec<u8>> = None;
    let mut next_tick = started;
    let mut limit_reached = false;
    let mut first_waited = 0u32;
    loop {
        if REC_CANCEL.load(Ordering::SeqCst) {
            return Ok(RecordOutcome::Cancelled);
        }
        if REC_STOP.load(Ordering::SeqCst) {
            break;
        }
        if frames.len() as u64 >= max_frames {
            limit_reached = true;
            break;
        }
        if frames.len() * dw as usize * dh as usize * 4 >= MEMORY_BUDGET_BYTES {
            limit_reached = true;
            break;
        }
        let now = Instant::now();
        if next_tick > now {
            std::thread::sleep(next_tick - now);
        }
        if REC_STOP.load(Ordering::SeqCst) || REC_CANCEL.load(Ordering::SeqCst) {
            continue;
        }
        next_tick += interval;
        REC_ELAPSED_MS.store(started.elapsed().as_millis() as u64, Ordering::SeqCst);
        match cap.grab_frame(0, Some(region)) {
            Ok(rgba) => {
                let mut scaled = scale_rgba_nearest(&rgba, req.width, req.height, dw, dh);
                if let Some(overlay) = &click_overlay {
                    overlay.paint(&mut scaled, dw, dh, screen_region);
                }
                last_frame = Some(scaled.clone());
                frames.push(scaled);
                REC_FRAMES.store(frames.len() as u32, Ordering::SeqCst);
            }
            Err(_) => {
                if let Some(prev) = &last_frame {
                    frames.push(prev.clone());
                    REC_FRAMES.store(frames.len() as u32, Ordering::SeqCst);
                } else {
                    // 首帧还没到：稍等再试，不占用帧预算
                    first_waited += 1;
                    next_tick = Instant::now();
                    if first_waited > 150 {
                        return Err("录制启动超时：未能抓取到屏幕画面".to_string());
                    }
                    std::thread::sleep(Duration::from_millis(15));
                }
            }
        }
    }
    drop(cap);
    drop(click_overlay);
    REC_ELAPSED_MS.store(started.elapsed().as_millis() as u64, Ordering::SeqCst);
    if REC_CANCEL.load(Ordering::SeqCst) {
        return Ok(RecordOutcome::Cancelled);
    }
    if frames.is_empty() {
        return Err("没有可保存的录制画面".to_string());
    }
    let configured = crate::commands::launcher::settings::get_settings()
        .map(|s| s.screenshot_save_dir)
        .unwrap_or_default();
    let data_dir = super::data_dir();
    let dir = super::image_io::resolve_save_dir(&data_dir, &configured);
    std::fs::create_dir_all(&dir).map_err(|e| format!("创建录制保存目录失败: {e}"))?;
    let stem = format!(
        "Recording_{}",
        chrono::Local::now().format("%Y-%m-%d_%H-%M-%S")
    );
    let path = unique_media_path(&dir, &stem, &req.format);
    REC_PROGRESS.store(0, Ordering::SeqCst);
    REC_ENCODING.store(true, Ordering::SeqCst);
    let frame_total = frames.len();
    let res = {
        let mut next_frame = |index: usize| -> Result<Vec<u8>, String> {
            frames
                .get(index)
                .cloned()
                .ok_or_else(|| "录像帧序号越界".to_string())
        };
        let mut on_frame = |done: usize, total: usize| {
            let value = (done * 1000 / total.max(1)).min(1000) as u32;
            REC_PROGRESS.store(value, Ordering::SeqCst);
        };
        encode_media(
            &path,
            &req.format,
            frame_total,
            dw,
            dh,
            RECORD_FPS,
            &mut next_frame,
            &mut on_frame,
        )
    };
    REC_ENCODING.store(false, Ordering::SeqCst);
    crate::exit_log::exit_log(&format!(
        "[截图] 录制编码{} format={} frames={} 源={}x{} 输出尺寸={}x{} 输出={} 总耗时={}ms",
        if res.is_ok() { "成功" } else { "失败" },
        req.format,
        frame_total,
        req.width,
        req.height,
        dw,
        dh,
        path.display(),
        started.elapsed().as_millis()
    ));
    match res {
        Ok(()) => Ok(RecordOutcome::Saved {
            path: path.to_string_lossy().to_string(),
            limit_reached,
            frames,
        }),
        Err(err) => {
            crate::exit_log::exit_log(&format!("[截图] 录制编码失败: {err}"));
            let _ = std::fs::remove_file(&path);
            Err(err)
        }
    }
}

#[tauri::command]
pub async fn screenshot_record_start(
    app: AppHandle,
    monitor: usize,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    format: String,
    cursor: bool,
    click_effect: bool,
) -> Result<(), String> {
    crate::runtime_tasks::require_enabled("screenshot")?;
    let fmt = match format.trim().to_ascii_lowercase().as_str() {
        "gif" => "gif".to_string(),
        "mp4" | "" => "mp4".to_string(),
        other => return Err(format!("不支持的录制格式: {other}")),
    };
    if REC_ACTIVE.swap(true, Ordering::SeqCst) {
        return Err("已有录制正在进行中".to_string());
    }
    let prepared = (|| -> Result<(MonitorInfo, isize), String> {
        let session = super::session_monitors().ok_or_else(|| "截图会话已结束".to_string())?;
        let info = session
            .into_iter()
            .find(|m| m.index == monitor)
            .ok_or_else(|| "显示器序号无效".to_string())?;
        if width < 16
            || height < 16
            || x.checked_add(width).map_or(true, |r| r > info.width)
            || y.checked_add(height).map_or(true, |b| b > info.height)
        {
            return Err("录制区域无效".to_string());
        }
        let foreground = super::session_foreground();
        Ok((info, foreground))
    })();
    let (info, foreground) = match prepared {
        Ok(v) => v,
        Err(err) => {
            REC_ACTIVE.store(false, Ordering::SeqCst);
            return Err(err);
        }
    };
    REC_STOP.store(false, Ordering::SeqCst);
    REC_CANCEL.store(false, Ordering::SeqCst);
    REC_FRAMES.store(0, Ordering::SeqCst);
    REC_ELAPSED_MS.store(0, Ordering::SeqCst);
    REC_ENCODING.store(false, Ordering::SeqCst);
    REC_PROGRESS.store(0, Ordering::SeqCst);
    set_status(&fmt, None, None, false);
    let (log_dw, log_dh) = scaled_dims(width, height, MAX_RECORD_SIDE);
    crate::exit_log::exit_log(&format!(
        "[截图] 开始录制 format={fmt} monitor={monitor} 区域=({x},{y},{width},{height}) 显示器={}x{} 输出尺寸={log_dw}x{log_dh}",
        info.width, info.height
    ));
    let region = (info.x + x as i32, info.y + y as i32, width, height);
    record_export::clear_session();
    if let Err(err) = windows::create_record_session_windows(&app, region, &info) {
        REC_ACTIVE.store(false, Ordering::SeqCst);
        set_status(&fmt, None, Some(err.clone()), false);
        return Err(err);
    }
    // 截图浮层保留 WebView 状态：录制所在显示器隐藏并鼠标穿透，其余显示器浮层销毁
    if let Err(err) = windows::suspend_overlays_for_recording(&app, monitor) {
        windows::destroy_record_frame(&app);
        windows::destroy_record_bar(&app);
        let _ = windows::resume_overlay_after_recording(&app, monitor);
        REC_ACTIVE.store(false, Ordering::SeqCst);
        set_status(&fmt, None, Some(err.clone()), false);
        return Err(err);
    }
    // 浮层隐藏后把焦点还给录制前的前台窗口，减少对用户操作的干扰
    #[cfg(windows)]
    if foreground != 0 {
        use windows_sys::Win32::UI::WindowsAndMessaging::SetForegroundWindow;
        unsafe {
            let _ = SetForegroundWindow(foreground as *mut core::ffi::c_void);
        }
    }
    #[cfg(not(windows))]
    let _ = foreground;
    let req = RecorderRequest {
        info,
        x,
        y,
        width,
        height,
        format: fmt.clone(),
        cursor,
        click_effect,
    };
    let app_for_task = app.clone();
    std::thread::spawn(move || {
        let _guard = ActiveGuard;
        let outcome =
            match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run_recorder(&req))) {
                Ok(res) => res,
                Err(_) => Err("录制线程异常退出".to_string()),
            };
        match outcome {
            Ok(RecordOutcome::Saved {
                path,
                limit_reached,
                frames,
            }) => {
                let (dw, dh) = scaled_dims(req.width, req.height, MAX_RECORD_SIDE);
                let finished = record_export::FinishedRecording {
                    monitor: req.info.index,
                    region: (
                        req.info.x + req.x as i32,
                        req.info.y + req.y as i32,
                        req.width,
                        req.height,
                    ),
                    format: req.format.clone(),
                    output_width: dw,
                    output_height: dh,
                    fps: RECORD_FPS,
                };
                record_export::finish_saved(&app_for_task, &finished, path, limit_reached, frames);
            }
            Ok(RecordOutcome::Cancelled) => {
                let message = "已取消录制".to_string();
                set_status(&req.format, None, Some(message.clone()), false);
                record_export::restore_overlay(&app_for_task, req.info.index, message);
            }
            Err(err) => {
                crate::exit_log::exit_log(&format!("[截图] 录制失败: {err}"));
                set_status(&req.format, None, Some(err.clone()), false);
                record_export::restore_overlay(&app_for_task, req.info.index, err);
            }
        }
    });
    Ok(())
}

#[tauri::command]
pub async fn screenshot_record_finish(cancel: bool) -> Result<(), String> {
    if REC_ACTIVE.load(Ordering::SeqCst) {
        if cancel {
            REC_CANCEL.store(true, Ordering::SeqCst);
        } else {
            REC_STOP.store(true, Ordering::SeqCst);
        }
    }
    Ok(())
}

#[tauri::command]
pub fn screenshot_record_status() -> Result<RecordingStatus, String> {
    Ok(snapshot())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scaled_dims_caps_size_and_keeps_even_dimensions() {
        assert_eq!(scaled_dims(1920, 1080, 960), (960, 540));
        assert_eq!(scaled_dims(391, 201, 960), (390, 200));
        assert_eq!(scaled_dims(1, 1, 960), (2, 2));
        let (w, h) = scaled_dims(3840, 2160, 960);
        assert_eq!((w, h), (960, 540));
    }
}
