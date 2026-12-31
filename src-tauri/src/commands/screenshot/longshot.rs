//! 手动滚动长截图：进入长截图模式后浮层缩成进度小窗，
//! 用户亲自在选区内滚动鼠标滚轮；程序检测向下滚轮，待停止滚动后抓取选区画面，
//! 用相邻帧重叠匹配追加新行。完成（Enter / 完成按钮）后编码当前拼接图并进入预览，
//! Esc / 取消则丢弃并关闭浮层。
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use base64::Engine;
use serde::Serialize;
use tauri::{AppHandle, Emitter};

mod preview;

use super::capture::{encode_png_fast, MonitorInfo};
use super::longshot_input::InputHooks;
use super::longshot_stitch::{IngestOutcome, LongShotAccumulator};
use super::longshot_window;
use super::windows;
use preview::encode_preview;

static LONG_RUNNING: AtomicBool = AtomicBool::new(false);
static LONG_FINISH: AtomicBool = AtomicBool::new(false);
/// 进度条创建失败等场景下通知工作线程静默退出（不销毁浮层/会话）。
static LONG_ABORT: AtomicBool = AtomicBool::new(false);
static LONG_RESULT: Mutex<Option<StoredLongShot>> = Mutex::new(None);

/// 长截图进度状态（供独立进度条窗口轮询）。
#[derive(Debug, Clone, Copy, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LongShotStatus {
    pub running: bool,
    pub finishing: bool,
    pub frames: u32,
    pub height: u32,
}

static LONG_STATUS: Mutex<LongShotStatus> = Mutex::new(LongShotStatus {
    running: false,
    finishing: false,
    frames: 0,
    height: 0,
});

fn update_status(f: impl FnOnce(&mut LongShotStatus)) {
    f(&mut LONG_STATUS.lock().unwrap_or_else(|e| e.into_inner()));
}
const CANCEL_MARKER: &str = "__longshot_cancelled__";
const ABORT_MARKER: &str = "__longshot_aborted__";
/// 单张长图最大高度（像素）。
const MAX_LONG_HEIGHT: u32 = 20000;
/// 最多抓取的滚动帧数（含首帧）。
const MAX_LONG_FRAMES: u32 = 60;
/// 最后一次滚轮后等待画面稳定的时间，再抓帧拼接。
const WHEEL_DEBOUNCE: Duration = Duration::from_millis(100);
/// 滚轮触发前画面至少需保持稳定的时间（避免在平滑滚动动画中途抓帧导致匹配失败）。
const WHEEL_MIN_STABLE: Duration = Duration::from_millis(60);
/// 持续排空 WGC 帧池的间隔，避免长时间不取帧后只拿到滚动前的旧缓冲帧。
const FRAME_POLL_INTERVAL: Duration = Duration::from_millis(24);
/// 画面内容停止变化后等待多久再触发拼接（覆盖拖动滚动条/键盘滚动等无滚轮事件的场景）。
const CONTENT_SETTLE: Duration = Duration::from_millis(120);
/// 工作线程主循环节拍（让低级钩子及时泵消息、尽快发现滚轮/按键）。
const LOOP_TICK: Duration = Duration::from_millis(8);

struct StoredLongShot {
    png: Vec<u8>,
    width: u32,
    height: u32,
}

/// 长截图进度事件（`screenshot-longshot-event`）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LongShotEvent {
    pub phase: String,
    pub frames: u32,
    pub height: u32,
    pub message: Option<String>,
    /// 当前已拼接画面的缩略预览 PNG（base64），仅 started/progress 时携带。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preview_base64: Option<String>,
}

/// 长截图结果（前端预览、复制、保存、贴图共用同一份 base64 PNG）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LongShotResult {
    pub png_base64: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone)]
struct Request {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}

fn lock_result() -> std::sync::MutexGuard<'static, Option<StoredLongShot>> {
    LONG_RESULT.lock().unwrap_or_else(|e| e.into_inner())
}

fn emit_event(
    app: &AppHandle,
    phase: &str,
    frames: u32,
    height: u32,
    message: Option<String>,
    preview_base64: Option<String>,
) {
    update_status(|status| match phase {
        "started" | "progress" => {
            status.running = true;
            status.finishing = false;
            status.frames = frames;
            status.height = height;
        }
        "done" | "error" => {
            status.running = false;
            status.finishing = false;
        }
        _ => {}
    });
    let payload = LongShotEvent {
        phase: phase.to_string(),
        frames,
        height,
        message,
        preview_base64,
    };
    if let Err(err) = app.emit("screenshot-longshot-event", payload) {
        crate::exit_log::exit_log(&format!("[截图] 发送长截图事件失败: {err}"));
    }
}

/// 非阻塞排空当前可用的 WGC 帧，把最新一帧写入 `latest`；内容变化时更新 `changed_at`。
/// 返回是否取到了与当前最新帧不同的画面。
fn drain_latest_frame(
    cap: &super::wgc::WgcCapture,
    region: (u32, u32, u32, u32),
    latest: &mut Vec<u8>,
    changed_at: &mut Instant,
) -> bool {
    let mut updated = false;
    for _ in 0..8 {
        match cap.grab_frame(0, Some(region)) {
            Ok(frame) => {
                if frame != *latest {
                    *latest = frame;
                    *changed_at = Instant::now();
                    updated = true;
                }
            }
            Err(_) => break,
        }
    }
    updated
}

fn ingest_frame(app: &AppHandle, acc: &mut LongShotAccumulator, frame: &[u8], reason: &str) {
    match acc.ingest(frame, MAX_LONG_HEIGHT) {
        IngestOutcome::Scrolled {
            appended,
            total_height,
        } => {
            crate::exit_log::exit_log(&format!(
                "[截图] 长截图抓帧 触发={reason} 结果=滚动 追加={appended} 帧数={} 高度={total_height}",
                acc.frames()
            ));
            emit_event(
                app,
                "progress",
                acc.frames(),
                total_height,
                None,
                encode_preview(acc),
            );
        }
        IngestOutcome::Identical => {
            crate::exit_log::exit_log(&format!(
                "[截图] 长截图抓帧 触发={reason} 结果=画面未变化 帧数={}",
                acc.frames()
            ));
        }
        IngestOutcome::NoMatch => {
            crate::exit_log::exit_log(&format!(
                "[截图] 长截图抓帧 触发={reason} 结果=未找到重叠区域 帧数={} 高度={}",
                acc.frames(),
                acc.height()
            ));
        }
    }
}

fn run_longshot(
    app: &AppHandle,
    monitor: &MonitorInfo,
    req: &Request,
) -> Result<(Vec<u8>, u32, u32), String> {
    let started_at = Instant::now();
    let (w, h) = (req.width, req.height);
    if w == 0 || h == 0 {
        return Err("长截图区域无效".to_string());
    }
    if LONG_ABORT.load(Ordering::SeqCst) {
        return Err(ABORT_MARKER.to_string());
    }
    let row_bytes = w as usize * 4;
    let region = (req.x, req.y, w, h);
    let cap = super::wgc::WgcCapture::start_monitor(monitor.x, monitor.y, false)?;
    let first = cap.grab_frame(1500, Some(region))?;
    if first.len() != row_bytes * h as usize {
        return Err("抓屏画面尺寸不匹配".to_string());
    }
    if LONG_ABORT.load(Ordering::SeqCst) {
        return Err(ABORT_MARKER.to_string());
    }
    let mut acc = LongShotAccumulator::new(w, h, first.clone());
    let mut latest = first;
    let mut latest_changed_at = Instant::now();
    let mut dirty = false;
    let hooks = InputHooks::install()?;
    crate::exit_log::exit_log(&format!(
        "[截图] 长截图开始 monitor={} 区域=({},{},{w},{h}) 首帧={w}x{h} 准备={}ms",
        monitor.index,
        req.x,
        req.y,
        started_at.elapsed().as_millis()
    ));
    emit_event(
        app,
        "started",
        acc.frames(),
        acc.height(),
        None,
        encode_preview(&acc),
    );
    let mut wheel_seen = hooks.wheel_seq();
    let mut wheel_pending_at: Option<Instant> = None;
    let mut finishing = false;
    let mut finish_started: Option<Instant> = None;
    let mut next_poll = Instant::now();
    loop {
        hooks.pump();
        if LONG_ABORT.swap(false, Ordering::SeqCst) {
            return Err(ABORT_MARKER.to_string());
        }
        if hooks.cancel_requested() || !super::session_alive() {
            return Err(CANCEL_MARKER.to_string());
        }
        if !finishing && (hooks.finish_requested() || LONG_FINISH.swap(false, Ordering::SeqCst)) {
            finishing = true;
            finish_started = Some(Instant::now());
            update_status(|status| status.finishing = true);
        }
        let seq = hooks.wheel_seq();
        if seq != wheel_seen {
            wheel_seen = seq;
            wheel_pending_at = Some(Instant::now());
        }
        let now = Instant::now();
        if now >= next_poll || finishing {
            next_poll = now + FRAME_POLL_INTERVAL;
            if drain_latest_frame(&cap, region, &mut latest, &mut latest_changed_at) {
                dirty = true;
            }
        }
        if finishing {
            // 刚滚完就点完成时，短暂等新画面到达再收尾。
            let deadline = if wheel_pending_at.is_some() {
                Some(Instant::now() + Duration::from_millis(150))
            } else {
                None
            };
            loop {
                if drain_latest_frame(&cap, region, &mut latest, &mut latest_changed_at) {
                    dirty = true;
                }
                let expired = deadline.map_or(true, |at| Instant::now() >= at);
                if dirty || expired {
                    break;
                }
                hooks.pump();
                std::thread::sleep(LOOP_TICK);
            }
            if dirty {
                ingest_frame(app, &mut acc, &latest, "完成");
            }
            break;
        }
        let wheel_due = wheel_pending_at.is_some_and(|at| at.elapsed() >= WHEEL_DEBOUNCE)
            && latest_changed_at.elapsed() >= WHEEL_MIN_STABLE;
        let content_settled = latest_changed_at.elapsed() >= CONTENT_SETTLE;
        if dirty && (wheel_due || content_settled) {
            // 触发前再排空一次，确保取到最新的一帧。
            let _ = drain_latest_frame(&cap, region, &mut latest, &mut latest_changed_at);
            let reason = if wheel_due { "滚轮" } else { "画面稳定" };
            ingest_frame(app, &mut acc, &latest, reason);
            dirty = false;
            wheel_pending_at = None;
            if acc.frames() >= MAX_LONG_FRAMES || acc.height() >= MAX_LONG_HEIGHT {
                break;
            }
        } else if wheel_pending_at.is_some_and(|at| at.elapsed() >= WHEEL_DEBOUNCE) && !dirty {
            wheel_pending_at = None;
        }
        std::thread::sleep(LOOP_TICK);
    }
    drop(hooks);
    let finish_ms = finish_started.map_or(0, |at| at.elapsed().as_millis());
    let final_h = acc.height();
    let final_frames = acc.frames();
    let png = encode_png_fast(acc.into_composite(), w, final_h)?;
    crate::exit_log::exit_log(&format!(
        "[截图] 长截图完成 帧数={final_frames} 宽={w} 高={final_h} 收尾={finish_ms}ms 输出PNG字节={}",
        png.len()
    ));
    Ok((png, w, final_h))
}

#[tauri::command]
pub async fn screenshot_longshot_start(
    app: AppHandle,
    monitor: usize,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
) -> Result<(), String> {
    crate::runtime_tasks::require_enabled("screenshot")?;
    if LONG_RUNNING.swap(true, Ordering::SeqCst) {
        return Err("长截图正在进行中".to_string());
    }
    let started = (|| -> Result<(MonitorInfo, Request), String> {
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
            return Err("长截图区域无效".to_string());
        }
        Ok((
            info,
            Request {
                x,
                y,
                width,
                height,
            },
        ))
    })();
    let (info, req) = match started {
        Ok(v) => v,
        Err(err) => {
            LONG_RUNNING.store(false, Ordering::SeqCst);
            update_status(|status| {
                status.running = false;
                status.finishing = false;
            });
            return Err(err);
        }
    };
    update_status(|status| {
        status.running = true;
        status.finishing = false;
        status.frames = 0;
        status.height = req.height;
    });
    LONG_FINISH.store(false, Ordering::SeqCst);
    LONG_ABORT.store(false, Ordering::SeqCst);
    lock_result().take();
    let region = (req.x, req.y, req.width, req.height);
    let prep_started = Instant::now();
    let scale = match longshot_window::prepare_longshot_window(&app, monitor, &info, region) {
        Ok(scale) => scale,
        Err(err) => {
            LONG_RUNNING.store(false, Ordering::SeqCst);
            update_status(|status| {
                status.running = false;
                status.finishing = false;
            });
            return Err(err);
        }
    };
    let prep_ms = prep_started.elapsed().as_millis();
    let app_for_task = app.clone();
    let info_for_task = info.clone();
    let req_for_task = req.clone();
    std::thread::spawn(move || {
        let result = run_longshot(&app_for_task, &info_for_task, &req_for_task);
        if matches!(&result, Err(err) if err == ABORT_MARKER) {
            LONG_RUNNING.store(false, Ordering::SeqCst);
            update_status(|status| {
                status.running = false;
                status.finishing = false;
            });
            return;
        }
        let cancelled = matches!(&result, Err(err) if err == CANCEL_MARKER);
        if cancelled {
            // 取消（进度条按钮 / 浮层被关闭 / 全局 Esc）：销毁进度条；若会话仍在则清理并销毁浮层
            longshot_window::destroy_longshot_bar(&app_for_task);
            if super::session_alive() {
                super::clear_session();
                windows::destroy_all_overlays(&app_for_task);
            }
            LONG_RUNNING.store(false, Ordering::SeqCst);
            update_status(|status| {
                status.running = false;
                status.finishing = false;
            });
            return;
        }
        let restore_err = longshot_window::end_longshot_window(&app_for_task, monitor).err();
        if let Some(err) = restore_err {
            crate::exit_log::exit_log(&format!("[截图] 恢复长截图浮层失败: {err}"));
        }
        LONG_RUNNING.store(false, Ordering::SeqCst);
        match result {
            Ok((png, w, h)) => {
                *lock_result() = Some(StoredLongShot {
                    png,
                    width: w,
                    height: h,
                });
                emit_event(&app_for_task, "done", 0, h, None, None);
            }
            Err(err) => {
                crate::exit_log::exit_log(&format!("[截图] 长截图失败: {err}"));
                emit_event(&app_for_task, "error", 0, 0, Some(err), None);
            }
        }
    });
    // 进度条窗口随后创建，与工作线程首帧准备并行；失败则中止线程并恢复浮层交互。
    let bar_started = Instant::now();
    if let Err(err) = longshot_window::create_longshot_bar(&app, &info, region, scale) {
        LONG_ABORT.store(true, Ordering::SeqCst);
        if let Err(restore_err) = longshot_window::restore_longshot_overlay(&app, monitor) {
            crate::exit_log::exit_log(&format!(
                "[截图] 长截图启动失败后恢复浮层失败: {restore_err}"
            ));
        }
        return Err(err);
    }
    crate::exit_log::exit_log(&format!(
        "[截图] 长截图窗口就绪 切换={prep_ms}ms 进度条={}ms",
        bar_started.elapsed().as_millis()
    ));
    Ok(())
}

/// 结束手动滚动长截图：让后台线程应用最后一帧并输出当前拼接结果。
#[tauri::command]
pub async fn screenshot_longshot_finish() -> Result<(), String> {
    crate::runtime_tasks::require_enabled("screenshot")?;
    if !LONG_RUNNING.load(Ordering::SeqCst) {
        return Err("长截图未进行".to_string());
    }
    LONG_FINISH.store(true, Ordering::SeqCst);
    update_status(|status| status.finishing = true);
    Ok(())
}

/// 长截图当前进度状态（独立进度条窗口轮询）。
#[tauri::command]
pub fn screenshot_longshot_status() -> Result<LongShotStatus, String> {
    Ok(*LONG_STATUS.lock().unwrap_or_else(|e| e.into_inner()))
}

#[tauri::command]
pub async fn screenshot_longshot_result() -> Result<LongShotResult, String> {
    let guard = lock_result();
    let stored = guard
        .as_ref()
        .ok_or_else(|| "长截图结果不存在".to_string())?;
    let png_base64 = base64::engine::general_purpose::STANDARD.encode(&stored.png);
    Ok(LongShotResult {
        png_base64,
        width: stored.width,
        height: stored.height,
    })
}
