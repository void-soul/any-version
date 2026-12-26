//! 桌面组件窗口：每个组件一个独立透明无边框窗口，作为桌面宿主 `SHELLDLL_DefView` 的原生子窗口。
//!
//! Win+D /「显示桌面」只切换顶层窗口，桌面子窗口随桌面保留；桌面宿主不可用时
//! 回退为顶层置底窗口。窗口位置对前端始终保持屏幕物理像素坐标。
use std::sync::{mpsc, OnceLock};
use std::thread::ThreadId;
use std::time::Duration;

use tauri::{
    AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};

#[cfg(windows)]
use super::host;
use super::layout::{clamp_rect, load_and_persist_prepared, lock_layout, read_prepared_layout};
use super::models::*;
use super::native_icons;

static MAIN_THREAD_ID: OnceLock<ThreadId> = OnceLock::new();

/// 在应用 setup（主线程）记录主线程 id，供 `on_main_thread` 判定是否已在主线程。
pub fn mark_main_thread() {
    let _ = MAIN_THREAD_ID.set(std::thread::current().id());
}

/// 当前线程是否为主线程（未记录主线程时返回 false，走异步投递路径）。
pub(crate) fn is_main_thread() -> bool {
    MAIN_THREAD_ID
        .get()
        .is_some_and(|id| *id == std::thread::current().id())
}

pub fn widget_label(id: &str) -> String {
    format!("{WIDGET_LABEL_PREFIX}{id}")
}

pub fn is_widget_label(label: &str) -> bool {
    label.starts_with(WIDGET_LABEL_PREFIX)
}

pub fn widget_id_from_label(label: &str) -> Option<&str> {
    label
        .strip_prefix(WIDGET_LABEL_PREFIX)
        .filter(|id| !id.is_empty())
}

/// 在主线程同步执行 `f` 并等待结果（最多 5 秒）。
///
/// 已在主线程时直接执行，否则投递到主线程并等待。同步 Tauri 命令就在主线程运行，
/// 若仍投递并阻塞等待会形成主线程自等待死锁（点击添加组件时整个应用卡死）。
pub fn on_main_thread<T: Send + 'static>(
    app: &AppHandle,
    f: impl FnOnce(AppHandle) -> T + Send + 'static,
) -> Result<T, String> {
    if is_main_thread() {
        return Ok(f(app.clone()));
    }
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

/// 主显示器工作区（物理像素）；取不到时回退 1920x1080。
pub fn primary_bounds(app: &AppHandle) -> ScreenBounds {
    match app.primary_monitor() {
        Ok(Some(monitor)) => {
            let area = monitor.work_area();
            ScreenBounds {
                x: area.position.x,
                y: area.position.y,
                width: area.size.width.max(1),
                height: area.size.height.max(1),
            }
        }
        _ => ScreenBounds {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        },
    }
}

/// 主显示器缩放因子（用于物理像素尺寸换算）；取不到时按 1.0。
pub fn primary_scale_factor(app: &AppHandle) -> f64 {
    app.primary_monitor()
        .ok()
        .flatten()
        .map(|monitor| monitor.scale_factor())
        .filter(|scale| scale.is_finite() && *scale > 0.0)
        .unwrap_or(1.0)
}

#[cfg(windows)]
fn widget_hwnd(win: &WebviewWindow) -> Result<windows_sys::Win32::Foundation::HWND, String> {
    win.hwnd()
        .map(|h| h.0 as *mut std::ffi::c_void)
        .map_err(|e| format!("获取桌面组件窗口句柄失败: {e}"))
}

fn window_alive(win: &WebviewWindow) -> bool {
    #[cfg(windows)]
    {
        widget_hwnd(win).is_ok_and(|hwnd| host::is_window(hwnd))
    }
    #[cfg(not(windows))]
    {
        let _ = win;
        true
    }
}

/// 创建或复用组件窗口（物理像素坐标，夹取到主显示器工作区），并挂接为桌面子窗口。
pub fn create_widget_window(app: &AppHandle, widget: &DesktopWidget) -> Result<(), String> {
    let widget = widget.clone();
    on_main_thread(app, move |app| create_on_main(&app, &widget))?
}

fn create_on_main(app: &AppHandle, widget: &DesktopWidget) -> Result<(), String> {
    let label = widget_label(&widget.id);
    let bounds = primary_bounds(app);
    let mut rect = widget.rect();
    clamp_rect(&mut rect, &widget.kind, &bounds);
    if let Some(win) = app.get_webview_window(&label) {
        if window_alive(&win) {
            return show_widget_window(&win, &rect);
        }
        let _ = win.destroy();
    }
    let url = format!("desktop.html?widget={}", widget.id);
    let win = WebviewWindowBuilder::new(app, &label, WebviewUrl::App(url.into()))
        .title("Kira Desktop")
        .decorations(false)
        .transparent(true)
        .skip_taskbar(true)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .shadow(false)
        .focused(false)
        .visible(false)
        .build()
        .map_err(|e| format!("创建桌面组件窗口失败: {e}"))?;
    show_widget_window(&win, &rect)?;
    Ok(())
}

/// 显示组件窗口并定位到给定屏幕物理像素矩形。
///
/// 优先挂接为 `SHELLDLL_DefView` 的原生子窗口（Win+D 自然保留）；挂接后不能再调用
/// Tauri/tao 的窗口标志 API（如 `show()` / `setResizable()`），因为 tao 会用内部 flags
/// 重写 GWL_STYLE 并抹掉 `WS_CHILD`；显隐与定位统一走原生 `SetWindowPos`。
/// 挂接失败时回退为顶层置底窗口，此时沿用 Tauri `show()` 同步 tao 的 VISIBLE 标志。
pub fn show_widget_window(win: &WebviewWindow, rect: &WidgetRect) -> Result<(), String> {
    #[cfg(windows)]
    {
        let hwnd = widget_hwnd(win)?;
        if host::is_window(hwnd) && (host::is_attached(hwnd) || host::attach_to_desktop(hwnd)) {
            if !host::place_child(hwnd, rect.x, rect.y, rect.width, rect.height, true) {
                return Err("显示桌面组件子窗口失败".into());
            }
            return Ok(());
        }
        crate::exit_log::exit_log(
            "[desktop] 未找到桌面宿主 SHELLDLL_DefView，组件窗口回退为顶层置底窗口",
        );
        win.set_size(PhysicalSize::new(rect.width.max(1), rect.height.max(1)))
            .map_err(|e| format!("设置桌面组件窗口尺寸失败: {e}"))?;
        win.set_position(PhysicalPosition::new(rect.x, rect.y))
            .map_err(|e| format!("定位桌面组件窗口失败: {e}"))?;
        win.show()
            .map_err(|e| format!("显示桌面组件窗口失败: {e}"))?;
        unsafe {
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                SetWindowPos, HWND_BOTTOM, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
            };
            SetWindowPos(
                hwnd,
                HWND_BOTTOM,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = rect;
        win.show()
            .map_err(|e| format!("显示桌面组件窗口失败: {e}"))?;
        let _ = win.set_always_on_bottom(true);
        Ok(())
    }
}

#[cfg(windows)]
fn apply_on_window(win: &WebviewWindow, rect: &WidgetRect) -> Result<(), String> {
    let hwnd = widget_hwnd(win)?;
    if host::is_window(hwnd) && (host::is_attached(hwnd) || host::attach_to_desktop(hwnd)) {
        if !host::place_child(hwnd, rect.x, rect.y, rect.width, rect.height, false) {
            return Err("定位桌面组件子窗口失败".into());
        }
        return Ok(());
    }
    win.set_size(PhysicalSize::new(rect.width.max(1), rect.height.max(1)))
        .map_err(|e| format!("调整组件尺寸失败: {e}"))?;
    win.set_position(PhysicalPosition::new(rect.x, rect.y))
        .map_err(|e| format!("移动组件失败: {e}"))?;
    Ok(())
}

#[cfg(not(windows))]
fn apply_on_window(win: &WebviewWindow, rect: &WidgetRect) -> Result<(), String> {
    win.set_size(PhysicalSize::new(rect.width.max(1), rect.height.max(1)))
        .map_err(|e| format!("调整组件尺寸失败: {e}"))?;
    win.set_position(PhysicalPosition::new(rect.x, rect.y))
        .map_err(|e| format!("移动组件失败: {e}"))?;
    Ok(())
}

/// 把夹取后的位置/尺寸同步回窗口（用户把组件拖出屏幕或缩得过小时纠偏）。
pub fn sync_widget_rect(app: &AppHandle, widget: &DesktopWidget) -> Result<(), String> {
    let widget = widget.clone();
    on_main_thread(app, move |app| {
        let Some(win) = app.get_webview_window(&widget_label(&widget.id)) else {
            return Ok(());
        };
        apply_on_window(&win, &widget.rect())
    })?
}

/// 拖拽/缩放过程中的实时定位（不写布局，不广播事件）。
pub fn apply_widget_rect(app: &AppHandle, id: &str, rect: &WidgetRect) -> Result<(), String> {
    let id = id.to_string();
    let rect = *rect;
    on_main_thread(app, move |app| {
        let Some(win) = app.get_webview_window(&widget_label(&id)) else {
            return Ok(());
        };
        apply_on_window(&win, &rect)
    })?
}

/// 销毁单个组件窗口；窗口不存在时忽略。
pub fn destroy_widget_window(app: &AppHandle, id: &str) {
    let label = widget_label(id);
    let closure_label = label.clone();
    let res = on_main_thread(app, move |app| {
        if let Some(win) = app.get_webview_window(&closure_label) {
            if let Err(err) = win.destroy() {
                crate::exit_log::exit_log(&format!(
                    "[desktop] 销毁组件窗口失败 {closure_label}: {err}"
                ));
            }
        }
    });
    if let Err(err) = res {
        crate::exit_log::exit_log(&format!("[desktop] 销毁组件窗口调度失败 {label}: {err}"));
    }
}

fn widget_labels(app: &AppHandle) -> Vec<String> {
    let mut labels: Vec<String> = app
        .webview_windows()
        .keys()
        .filter(|label| is_widget_label(label))
        .cloned()
        .collect();
    labels.sort();
    labels
}

/// 销毁全部桌面组件窗口（模块禁用时调用）。
pub fn close_all_widget_windows(app: &AppHandle) -> Result<(), String> {
    on_main_thread(app, move |app| {
        for label in widget_labels(&app) {
            if let Some(win) = app.get_webview_window(&label) {
                if let Err(err) = win.destroy() {
                    crate::exit_log::exit_log(&format!(
                        "[desktop] 销毁组件窗口失败 {label}: {err}"
                    ));
                }
            }
        }
        Ok(())
    })?
}

fn restore_on_main(app: &AppHandle, layout: &DesktopLayout) -> Result<(), String> {
    let mut errors = Vec::new();
    for widget in &layout.widgets {
        if !layout.enabled || !widget.visible {
            continue;
        }
        if let Err(err) = create_on_main(app, widget) {
            errors.push(err);
        }
    }
    for label in widget_labels(app) {
        let Some(id) = widget_id_from_label(&label) else {
            continue;
        };
        let keep = layout.enabled && layout.widgets.iter().any(|w| w.id == id && w.visible);
        if !keep {
            if let Some(win) = app.get_webview_window(&label) {
                let _ = win.destroy();
            }
        }
    }
    native_icons::apply_for_layout(layout);
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("；"))
    }
}

/// 桌面宿主（Explorer）重建后检查组件窗口：已销毁或未挂接时按布局重建/重新挂接。
pub fn recover_widget_host_if_needed(app: &AppHandle) {
    #[cfg(windows)]
    {
        if host::find_desktop_host().is_none() {
            return;
        }
        let res = on_main_thread(app, move |app| {
            let labels = widget_labels(&app);
            let windows_stale = labels
                .iter()
                .any(|label| match app.get_webview_window(label) {
                    Some(win) => widget_hwnd(&win)
                        .map(|hwnd| !host::is_window(hwnd) || !host::is_attached(hwnd))
                        .unwrap_or(true),
                    None => true,
                });
            if !labels.is_empty() && !windows_stale {
                return;
            }
            let bounds = primary_bounds(&app);
            let scale = primary_scale_factor(&app);
            let layout = {
                let _guard = lock_layout();
                read_prepared_layout(&bounds, scale)
            };
            let stale = if labels.is_empty() {
                layout.enabled && layout.widgets.iter().any(|w| w.visible)
            } else {
                windows_stale
            };
            if !stale {
                return;
            }
            crate::exit_log::exit_log("[desktop] 桌面宿主变化，重新挂接组件窗口");
            if let Err(err) = restore_on_main(&app, &layout) {
                crate::exit_log::exit_log(&format!("[desktop] 重新挂接组件窗口失败: {err}"));
            }
        });
        if let Err(err) = res {
            crate::exit_log::exit_log(&format!("[desktop] 检查桌面宿主失败: {err}"));
        }
    }
    #[cfg(not(windows))]
    {
        let _ = app;
    }
}

/// 把给定布局应用到窗口层（创建/销毁组件窗口并同步原生图标），调用方可来自任意线程。
pub fn apply_layout_windows(app: &AppHandle, layout: &DesktopLayout) -> Result<(), String> {
    let layout = layout.clone();
    on_main_thread(app, move |app| restore_on_main(&app, &layout))?
}

/// 按布局恢复全部可见组件窗口（幂等；模块被禁用时直接跳过）。
pub fn restore_widget_windows(app: &AppHandle) -> Result<(), String> {
    if !crate::runtime_tasks::is_enabled("desktop") {
        return Ok(());
    }
    let bounds = primary_bounds(app);
    let scale = primary_scale_factor(app);
    let layout = load_and_persist_prepared(&bounds, scale);
    let result = apply_layout_windows(app, &layout);
    super::runtime::sync(app, &layout);
    if result.is_ok() {
        super::display::note_context(bounds, scale);
    }
    result
}
