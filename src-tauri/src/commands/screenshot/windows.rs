//! 截图相关窗口：每显示器一个浮层、每个贴图一个独立窗口、录制控制条。
//!
//! 所有窗口的创建 / 定位 / 显示 / 聚焦都在主线程执行并检查结果，
//! 失败时写 `exit_log`，避免「窗口没显示但会话仍占用导致热键失灵」。
use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Mutex};
use std::time::Duration;

use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};

use super::capture::MonitorInfo;

pub const OVERLAY_PREFIX: &str = "screenshot-overlay-";
pub const PIN_PREFIX: &str = "screenshot-pin-";
pub const RECORD_BAR_LABEL: &str = "screenshot-record-bar";
pub const RECORD_FRAME_LABEL: &str = "screenshot-record-frame";

static OVERLAY_SEQ: AtomicU64 = AtomicU64::new(1);
/// 主动销毁（关闭会话、长截图切换等）的窗口标签，避免销毁回调误判为外部关闭。
/// 按窗口标签记录，因为 Destroyed 事件在 destroy() 之后异步到达，全局布尔标志会失效。
static INTENTIONAL_LABELS: Mutex<Option<HashSet<String>>> = Mutex::new(None);

pub fn overlay_label(monitor_index: usize) -> String {
    let seq = OVERLAY_SEQ.fetch_add(1, Ordering::SeqCst);
    format!("{OVERLAY_PREFIX}{seq}-{monitor_index}")
}

pub fn pin_label(id: u64) -> String {
    format!("{PIN_PREFIX}{id}")
}

pub fn is_overlay_label(label: &str) -> bool {
    label.starts_with(OVERLAY_PREFIX)
}

pub fn overlay_monitor_index(label: &str) -> Option<usize> {
    label
        .strip_prefix(OVERLAY_PREFIX)?
        .rsplit_once('-')?
        .1
        .parse()
        .ok()
}

/// 查询并移除「主动销毁」标记；返回 true 表示该窗口是程序自己关闭的。
pub fn consume_intentional(label: &str) -> bool {
    let mut guard = INTENTIONAL_LABELS.lock().unwrap_or_else(|e| e.into_inner());
    guard.get_or_insert_with(HashSet::new).remove(label)
}

/// 在主线程同步执行 `f` 并等待结果（最多 5 秒）。
/// 不能在主线程自身调用，否则会超时。
pub fn on_main_thread<T: Send + 'static>(
    app: &AppHandle,
    f: impl FnOnce(AppHandle) -> T + Send + 'static,
) -> Result<T, String> {
    let (tx, rx) = mpsc::channel();
    let app_for_main = app.clone();
    app.run_on_main_thread(move || {
        let out = f(app_for_main);
        let _ = tx.send(out);
    })
    .map_err(|e| format!("切换到主线程失败: {e}"))?;
    rx.recv_timeout(Duration::from_secs(5))
        .map_err(|e| format!("等待主线程执行超时: {e}"))
}

pub fn overlay_labels(app: &AppHandle) -> Vec<String> {
    let mut labels: Vec<String> = app
        .webview_windows()
        .keys()
        .filter(|label| is_overlay_label(label))
        .cloned()
        .collect();
    labels.sort();
    labels
}

pub fn has_overlays(app: &AppHandle) -> bool {
    !overlay_labels(app).is_empty()
}

/// 屏幕捕获排除（Win10 2004+）：让浮层/录制条不会被 WGC / BitBlt 截进画面。
pub(super) fn exclude_from_capture(win: &WebviewWindow) {
    #[cfg(windows)]
    {
        use windows::Win32::UI::WindowsAndMessaging::{
            SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE,
        };
        match win.hwnd() {
            Ok(hwnd) => {
                if let Err(err) = unsafe { SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE) }
                {
                    crate::exit_log::exit_log(&format!(
                        "[截图] 设置捕获排除失败（系统可能不支持）: {err}"
                    ));
                }
            }
            Err(err) => crate::exit_log::exit_log(&format!("[截图] 获取窗口句柄失败: {err}")),
        }
    }
    #[cfg(not(windows))]
    let _ = win;
}

/// 为一个显示器创建无边框透明置顶浮层，并按物理像素铺满该显示器。
/// 只创建并加载页面、保持隐藏；抓屏结果写入会话后再由 `show_overlays` 显示，
/// 这样 WebView 窗口创建与页面加载可以和抓屏并行，减少热键后的等待。
pub fn create_overlay(app: &AppHandle, monitor: &MonitorInfo) -> Result<(), String> {
    let monitor = monitor.clone();
    let res = on_main_thread(app, move |app| create_overlay_on_main(&app, &monitor))?;
    res
}

fn create_overlay_on_main(app: &AppHandle, monitor: &MonitorInfo) -> Result<(), String> {
    let label = overlay_label(monitor.index);
    let url = format!("screenshot.html?popup=screenshot&monitor={}", monitor.index);
    let win = WebviewWindowBuilder::new(app, &label, WebviewUrl::App(url.into()))
        .title("Kira Screenshot")
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .shadow(false)
        .visible(false)
        .build()
        .map_err(|e| format!("创建截图浮层失败: {e}"))?;
    if let Err(err) = win.set_position(PhysicalPosition::new(monitor.x, monitor.y)) {
        crate::exit_log::exit_log(&format!("[截图] 定位浮层失败 {label}: {err}"));
    }
    if let Err(err) = win.set_size(PhysicalSize::new(
        monitor.width.max(1),
        monitor.height.max(1),
    )) {
        crate::exit_log::exit_log(&format!("[截图] 设置浮层尺寸失败 {label}: {err}"));
    }
    exclude_from_capture(&win);
    let app_handle = app.clone();
    let event_label = label.clone();
    win.on_window_event(move |event| {
        if let tauri::WindowEvent::Destroyed = event {
            super::handle_overlay_destroyed(&app_handle, &event_label);
        }
    });
    Ok(())
}

/// 显示并聚焦指定显示器对应的已准备浮层（主线程执行）。
pub fn show_overlays(app: &AppHandle, monitor_indices: &[usize]) -> Result<(), String> {
    let monitor_indices = monitor_indices.to_vec();
    on_main_thread(app, move |app| {
        let labels = overlay_labels(&app);
        let mut shown = 0usize;
        let mut first_err: Option<String> = None;
        for label in labels {
            let Some(index) = overlay_monitor_index(&label) else {
                continue;
            };
            if !monitor_indices.contains(&index) {
                continue;
            }
            let Some(win) = app.get_webview_window(&label) else {
                continue;
            };
            if let Err(err) = win.show() {
                first_err.get_or_insert(format!("显示截图浮层失败: {err}"));
                continue;
            }
            shown += 1;
            focus_window(&win);
        }
        if let Some(err) = first_err {
            return Err(err);
        }
        if shown == 0 {
            return Err("没有可显示的截图浮层".to_string());
        }
        Ok(())
    })?
}

pub(super) fn focus_window(win: &WebviewWindow) {
    if let Err(err) = win.set_focus() {
        crate::exit_log::exit_log(&format!("[截图] 聚焦窗口失败 {}: {err}", win.label()));
    }
    let webview: &tauri::Webview<tauri::Wry> = win.as_ref();
    let _ = webview.set_focus();
}

/// 已存在浮层时重新置顶并聚焦（热键重复触发不应静默忽略）。
pub fn focus_overlays(app: &AppHandle) -> Result<(), String> {
    on_main_thread(app, |app| {
        let labels = overlay_labels(&app);
        if labels.is_empty() {
            return Err("没有可聚焦的截图浮层".to_string());
        }
        let mut first_err: Option<String> = None;
        for label in labels {
            if let Some(win) = app.get_webview_window(&label) {
                let _ = win.set_always_on_top(true);
                if let Err(err) = win.show() {
                    first_err.get_or_insert(format!("显示浮层失败: {err}"));
                }
                focus_window(&win);
            }
        }
        match first_err {
            Some(err) => Err(err),
            None => Ok(()),
        }
    })?
}

/// 找到指定显示器当前使用的浮层窗口标签。
pub fn overlay_label_for_monitor(app: &AppHandle, monitor_index: usize) -> Option<String> {
    overlay_labels(app)
        .into_iter()
        .find(|label| overlay_monitor_index(label) == Some(monitor_index))
}

/// 录制开始：隐藏正在录制的显示器浮层（保留 WebView 状态），销毁其余显示器浮层。
pub fn suspend_overlays_for_recording(app: &AppHandle, monitor_index: usize) -> Result<(), String> {
    on_main_thread(app, move |app| {
        let keep = overlay_label_for_monitor(&app, monitor_index);
        for label in overlay_labels(&app) {
            if Some(label.as_str()) == keep.as_deref() {
                if let Some(win) = app.get_webview_window(&label) {
                    if let Err(err) = win.set_ignore_cursor_events(true) {
                        crate::exit_log::exit_log(&format!(
                            "[截图] 设置录制中浮层鼠标穿透失败 {label}: {err}"
                        ));
                    }
                    if let Err(err) = win.hide() {
                        crate::exit_log::exit_log(&format!(
                            "[截图] 隐藏录制中浮层失败 {label}: {err}"
                        ));
                    }
                }
            } else {
                destroy_window(&app, &label);
            }
        }
        Ok(())
    })?
}

/// 录制结束/取消/失败：恢复被隐藏的浮层并聚焦，返回浮层标签；浮层不存在返回 None。
pub fn resume_overlay_after_recording(
    app: &AppHandle,
    monitor_index: usize,
) -> Result<Option<String>, String> {
    on_main_thread(app, move |app| {
        let Some(label) = overlay_label_for_monitor(&app, monitor_index) else {
            return Ok(None);
        };
        let Some(win) = app.get_webview_window(&label) else {
            return Ok(None);
        };
        if let Err(err) = win.set_ignore_cursor_events(false) {
            crate::exit_log::exit_log(&format!("[截图] 恢复浮层鼠标事件失败 {label}: {err}"));
        }
        win.show().map_err(|e| format!("恢复截图浮层失败: {e}"))?;
        let _ = win.set_always_on_top(true);
        focus_window(&win);
        Ok(Some(label))
    })?
}

/// 创建一个贴图窗口：初始位置与尺寸均为物理像素（虚拟屏幕坐标系）。
/// `media` 为 `Some("mp4"|"gif")` 时创建录制媒体贴图，否则为 PNG 图片贴图。
pub fn create_pin(
    app: &AppHandle,
    id: u64,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    media: Option<String>,
) -> Result<(), String> {
    on_main_thread(app, move |app| {
        let label = pin_label(id);
        let url = match media.as_deref() {
            Some(format) => format!("index.html?popup=screenshot-pin&id={id}&media={format}"),
            None => format!("index.html?popup=screenshot-pin&id={id}"),
        };
        let win = WebviewWindowBuilder::new(&app, &label, WebviewUrl::App(url.into()))
            .title("Kira Pin")
            .decorations(false)
            .transparent(true)
            .always_on_top(true)
            .skip_taskbar(true)
            .resizable(true)
            .maximizable(false)
            .minimizable(false)
            .shadow(true)
            .visible(false)
            .build()
            .map_err(|e| format!("创建贴图窗口失败: {e}"))?;
        if let Err(err) = win.set_position(PhysicalPosition::new(x, y)) {
            crate::exit_log::exit_log(&format!("[截图] 定位贴图失败 {label}: {err}"));
        }
        if let Err(err) = win.set_size(PhysicalSize::new(width.max(1), height.max(1))) {
            crate::exit_log::exit_log(&format!("[截图] 设置贴图尺寸失败 {label}: {err}"));
        }
        let event_label = label.clone();
        win.on_window_event(move |event| {
            if let tauri::WindowEvent::Destroyed = event {
                consume_intentional(&event_label);
                super::pin_commands::handle_pin_destroyed(id);
            }
        });
        // 贴图右键菜单由 `screenshot_pin_menu` 弹出原生菜单：打开所在文件夹由后端直接处理，
        // 其余选中项转成事件发给贴图页面。
        let app_for_menu = app.clone();
        win.on_menu_event(move |window, event| {
            let action = event.id().0.clone();
            if action == "open_folder" {
                super::pin_commands::reveal_pin_folder(id);
                return;
            }
            if let Err(err) =
                app_for_menu.emit_to(window.label().to_string(), "screenshot-pin-action", action)
            {
                crate::exit_log::exit_log(&format!("[截图] 发送贴图菜单动作失败: {err}"));
            }
        });
        win.show().map_err(|e| format!("显示贴图失败: {e}"))?;
        focus_window(&win);
        Ok(())
    })?
}

/// 直接销毁窗口（不触发关闭确认流程）；窗口不存在时忽略。
pub fn destroy_window(app: &AppHandle, label: &str) {
    if let Some(win) = app.get_webview_window(label) {
        INTENTIONAL_LABELS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_or_insert_with(HashSet::new)
            .insert(label.to_string());
        let _ = win.destroy();
    }
}

/// 销毁全部显示器浮层窗口。
pub fn destroy_all_overlays(app: &AppHandle) {
    for label in overlay_labels(app) {
        destroy_window(app, &label);
    }
}

/// 创建录制期间的选区框与控制条（均排除出屏幕捕获）。
pub fn create_record_session_windows(
    app: &AppHandle,
    region: (i32, i32, u32, u32),
    monitor: &MonitorInfo,
) -> Result<(), String> {
    let monitor = monitor.clone();
    on_main_thread(app, move |app| {
        if let Err(err) = create_record_frame_on_main(&app, region) {
            return Err(err);
        }
        if let Err(err) = create_record_bar_on_main(&app, region, &monitor) {
            destroy_record_frame_on_main(&app);
            return Err(err);
        }
        Ok(())
    })?
}

/// 创建录制选区框：透明、鼠标穿透、不抢焦点，仅绘制红色边框标明录制范围。
fn create_record_frame_on_main(
    app: &AppHandle,
    region: (i32, i32, u32, u32),
) -> Result<(), String> {
    destroy_record_frame_on_main(app);
    let (x, y, width, height) = region;
    let url = "index.html?popup=screenshot-record-frame";
    let win = WebviewWindowBuilder::new(app, RECORD_FRAME_LABEL, WebviewUrl::App(url.into()))
        .title("Kira Recording Frame")
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .shadow(false)
        .visible(false)
        .focused(false)
        .build()
        .map_err(|e| format!("创建录制选区框失败: {e}"))?;
    let _ = win.set_size(PhysicalSize::new(width.max(1), height.max(1)));
    let _ = win.set_position(PhysicalPosition::new(x, y));
    exclude_from_capture(&win);
    if let Err(err) = win.set_ignore_cursor_events(true) {
        crate::exit_log::exit_log(&format!("[截图] 设置录制选区框鼠标穿透失败: {err}"));
    }
    if let Err(err) = win.show() {
        destroy_record_frame_on_main(app);
        return Err(format!("显示录制选区框失败: {err}"));
    }
    Ok(())
}

pub(super) fn destroy_record_frame_on_main(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(RECORD_FRAME_LABEL) {
        let _ = win.destroy();
    }
}

pub fn destroy_record_frame(app: &AppHandle) {
    let _ = on_main_thread(app, |app| destroy_record_frame_on_main(&app));
}

fn create_record_bar_on_main(
    app: &AppHandle,
    region: (i32, i32, u32, u32),
    monitor: &MonitorInfo,
) -> Result<(), String> {
    destroy_record_bar_on_main(app);
    const BAR_W: i32 = 320;
    const BAR_H: i32 = 72;
    let (rx, ry, rw, rh) = region;
    let max_x = monitor.x + monitor.width as i32 - BAR_W - 8;
    let min_x = monitor.x + 8;
    let max_y = monitor.y + monitor.height as i32 - BAR_H - 48;
    let min_y = monitor.y + 8;
    let x = (rx + rw as i32 - BAR_W).clamp(min_x, max_x.max(min_x));
    let below = ry + rh as i32 + 10;
    let above = ry - BAR_H - 10;
    let y = if below <= max_y {
        below
    } else if above >= min_y {
        above
    } else {
        (ry + rh as i32 - BAR_H - 10).clamp(min_y, max_y.max(min_y))
    };
    let url = "index.html?popup=screenshot-recording";
    let win = WebviewWindowBuilder::new(app, RECORD_BAR_LABEL, WebviewUrl::App(url.into()))
        .title("Kira Recording")
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .shadow(false)
        .visible(false)
        .focused(false)
        .build()
        .map_err(|e| format!("创建录制控制条失败: {e}"))?;
    let _ = win.set_size(PhysicalSize::new(BAR_W as u32, BAR_H as u32));
    let _ = win.set_position(PhysicalPosition::new(x, y));
    exclude_from_capture(&win);
    if let Err(err) = win.show() {
        return Err(format!("显示录制控制条失败: {err}"));
    }
    Ok(())
}

pub(super) fn destroy_record_bar_on_main(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(RECORD_BAR_LABEL) {
        let _ = win.destroy();
    }
}

pub fn destroy_record_bar(app: &AppHandle) {
    let _ = on_main_thread(app, |app| destroy_record_bar_on_main(&app));
}
