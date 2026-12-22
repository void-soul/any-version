//! 长截图窗口：滚动期间浮层保持全屏，但鼠标事件穿透到下方目标窗口，
//! 前端只渲染选区暗化遮罩与边框；进度与完成/取消按钮放在独立小进度条窗口。
//! 结束后恢复浮层可交互并聚焦，进度条窗口销毁。
use tauri::{
    AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};

use super::capture::MonitorInfo;
use super::windows;

pub const LONGSHOT_BAR_LABEL: &str = "screenshot-longshot-bar";

fn longshot_overlay(app: &AppHandle, monitor_index: usize) -> Option<WebviewWindow> {
    let mut target: Option<WebviewWindow> = None;
    for label in windows::overlay_labels(app) {
        if windows::overlay_monitor_index(&label) == Some(monitor_index) {
            target = app.get_webview_window(&label);
        }
    }
    target
}

fn destroy_longshot_bar_on_main(app: &AppHandle) {
    if app.get_webview_window(LONGSHOT_BAR_LABEL).is_some() {
        windows::destroy_window(app, LONGSHOT_BAR_LABEL);
    }
}

/// 销毁长截图进度条窗口（不存在时忽略）。
pub fn destroy_longshot_bar(app: &AppHandle) {
    let _ = windows::on_main_thread(app, |app| destroy_longshot_bar_on_main(&app));
}

/// 长截图开始（快速路径）：浮层保持全屏并开启鼠标穿透（滚动直达目标窗口），
/// 其余显示器浮层隐藏，并把前台焦点交给选区下的目标窗口；返回浮层缩放比。
/// 进度条窗口与抓帧线程随后并行启动，不阻塞鼠标穿透与焦点切换。
pub fn prepare_longshot_window(
    app: &AppHandle,
    monitor_index: usize,
    monitor: &MonitorInfo,
    region: (u32, u32, u32, u32),
) -> Result<f64, String> {
    let monitor = monitor.clone();
    windows::on_main_thread(app, move |app| {
        let labels = windows::overlay_labels(&app);
        let Some(target) = longshot_overlay(&app, monitor_index) else {
            return Err("找不到当前显示器的截图浮层".to_string());
        };
        for label in &labels {
            if Some(label.as_str()) != Some(target.label()) {
                if let Some(win) = app.get_webview_window(label) {
                    let _ = win.hide();
                }
            }
        }
        if let Err(err) = target.set_ignore_cursor_events(true) {
            crate::exit_log::exit_log(&format!("[截图] 设置长截图浮层鼠标穿透失败: {err}"));
        }
        let _ = target.show();
        let cx = monitor.x + region.0 as i32 + region.2 as i32 / 2;
        let cy = monitor.y + region.1 as i32 + region.3 as i32 / 2;
        super::longshot_input::focus_window_under_point(cx, cy);
        let scale = target.scale_factor().unwrap_or(1.0);
        Ok(if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        })
    })?
}

/// 创建并显示长截图进度条小窗（不抢焦点）。
pub fn create_longshot_bar(
    app: &AppHandle,
    monitor: &MonitorInfo,
    region: (u32, u32, u32, u32),
    scale: f64,
) -> Result<(), String> {
    let monitor = monitor.clone();
    windows::on_main_thread(app, move |app| {
        create_longshot_bar_on_main(&app, &monitor, region, scale)
    })?
}

/// 长截图启动失败回滚：恢复当前显示器浮层的鼠标交互并聚焦（保留其它浮层现状）。
pub fn restore_longshot_overlay(app: &AppHandle, monitor_index: usize) -> Result<(), String> {
    windows::on_main_thread(app, move |app| {
        let Some(target) = longshot_overlay(&app, monitor_index) else {
            return Err("找不到当前显示器的截图浮层".to_string());
        };
        if let Err(err) = target.set_ignore_cursor_events(false) {
            crate::exit_log::exit_log(&format!("[截图] 恢复长截图浮层鼠标交互失败: {err}"));
        }
        windows::focus_window(&target);
        Ok(())
    })?
}

fn create_longshot_bar_on_main(
    app: &AppHandle,
    monitor: &MonitorInfo,
    region: (u32, u32, u32, u32),
    scale: f64,
) -> Result<(), String> {
    destroy_longshot_bar_on_main(app);
    const BAR_W_CSS: f64 = 520.0;
    const BAR_H_CSS: f64 = 76.0;
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let bar_w = (BAR_W_CSS * scale).round() as i32;
    let bar_h = (BAR_H_CSS * scale).round() as i32;
    let margin = (8.0 * scale).round() as i32;
    let gap = (10.0 * scale).round() as i32;
    let (rx, ry, rw, rh) = (
        monitor.x + region.0 as i32,
        monitor.y + region.1 as i32,
        region.2 as i32,
        region.3 as i32,
    );
    let min_x = monitor.x + margin;
    let max_x = (monitor.x + monitor.width as i32 - bar_w - margin).max(min_x);
    let min_y = monitor.y + margin;
    let max_y = (monitor.y + monitor.height as i32 - bar_h - margin).max(min_y);
    let x = (rx + rw - bar_w).clamp(min_x, max_x);
    let below = ry + rh + gap;
    let above = ry - bar_h - gap;
    let y = if below <= max_y {
        below
    } else if above >= min_y {
        above
    } else {
        max_y
    };
    let url = "screenshot.html?popup=screenshot-longshot";
    let win = WebviewWindowBuilder::new(app, LONGSHOT_BAR_LABEL, WebviewUrl::App(url.into()))
        .title("Kira Long Screenshot")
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
        .map_err(|e| format!("创建长截图进度条失败: {e}"))?;
    let _ = win.set_size(PhysicalSize::new(bar_w.max(1) as u32, bar_h.max(1) as u32));
    let _ = win.set_position(PhysicalPosition::new(x, y));
    windows::exclude_from_capture(&win);
    win.show()
        .map_err(|e| format!("显示长截图进度条失败: {e}"))?;
    Ok(())
}

/// 长截图结束：销毁其他显示器浮层与进度条，恢复发起显示器浮层可交互并聚焦。
pub fn end_longshot_window(app: &AppHandle, monitor_index: usize) -> Result<(), String> {
    windows::on_main_thread(app, move |app| {
        destroy_longshot_bar_on_main(&app);
        let labels = windows::overlay_labels(&app);
        let mut target_label: Option<String> = None;
        for label in &labels {
            if windows::overlay_monitor_index(label) == Some(monitor_index) {
                target_label = Some(label.clone());
            }
        }
        for label in &labels {
            if Some(label) != target_label.as_ref() {
                windows::destroy_window(&app, label);
            }
        }
        let Some(label) = target_label else {
            return Err("找不到当前显示器的截图浮层".to_string());
        };
        let Some(target) = app.get_webview_window(&label) else {
            return Err("截图浮层已关闭".to_string());
        };
        if let Err(err) = target.set_ignore_cursor_events(false) {
            crate::exit_log::exit_log(&format!("[截图] 恢复长截图浮层鼠标交互失败: {err}"));
        }
        target
            .show()
            .map_err(|e| format!("恢复截图浮层失败: {e}"))?;
        windows::focus_window(&target);
        Ok(())
    })?
}
