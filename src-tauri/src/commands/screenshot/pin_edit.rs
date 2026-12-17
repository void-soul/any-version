//! 贴图编辑窗口与显示器度量：读取光标所在显示器的工作区/缩放比例，
//! 并创建可移动缩放的独立编辑窗口（加载贴图 PNG，复用标注画布）。
use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder};

use super::pin_layout::{self, WorkArea};
use super::windows;

pub const EDIT_PREFIX: &str = "screenshot-pin-edit-";

pub fn edit_label(id: u64) -> String {
    format!("{EDIT_PREFIX}{id}")
}

/// 当前鼠标位置（虚拟屏幕物理坐标）；取不到时退回 (100, 100)。
pub fn cursor_position() -> (i32, i32) {
    #[cfg(windows)]
    {
        use ::windows::Win32::Foundation::POINT;
        use ::windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
        let mut point = POINT { x: 0, y: 0 };
        if unsafe { GetCursorPos(&mut point) }.is_ok() {
            return (point.x, point.y);
        }
    }
    (100, 100)
}

/// 指定坐标所在显示器的工作区（物理像素）与缩放比例；取不到时退回主显示器 / 1920x1080。
pub fn monitor_metrics_at(app: &AppHandle, x: i32, y: i32) -> (WorkArea, f64) {
    let monitor = app
        .monitor_from_point(x as f64, y as f64)
        .ok()
        .flatten()
        .or_else(|| app.primary_monitor().ok().flatten());
    match monitor {
        Some(monitor) => {
            let area = monitor.work_area();
            let scale = monitor.scale_factor();
            (
                WorkArea {
                    x: area.position.x,
                    y: area.position.y,
                    width: area.size.width.max(1),
                    height: area.size.height.max(1),
                },
                if scale.is_finite() && scale > 0.0 {
                    scale
                } else {
                    1.0
                },
            )
        }
        None => (
            WorkArea {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            },
            1.0,
        ),
    }
}

/// 创建（或聚焦已存在的）贴图编辑窗口，初始尺寸按图片适配当前显示器工作区。
pub fn open_pin_edit(
    app: &AppHandle,
    id: u64,
    invert: bool,
    natural_w: u32,
    natural_h: u32,
) -> Result<(), String> {
    let (cursor_x, cursor_y) = cursor_position();
    let (work, scale) = monitor_metrics_at(app, cursor_x, cursor_y);
    let preview = pin_layout::fit_preview(natural_w, natural_h, work, cursor_x, cursor_y);
    let pad_x = (48.0 * scale).round() as u32;
    let toolbar_h = (150.0 * scale).round() as u32;
    let width = preview
        .width
        .saturating_add(pad_x.saturating_mul(2))
        .clamp(1, work.width);
    let height = preview
        .height
        .saturating_add(toolbar_h)
        .clamp(1, work.height);
    let x = work.x + (work.width as i32 - width as i32) / 2;
    let y = work.y + (work.height as i32 - height as i32) / 2;
    let label = edit_label(id);
    windows::on_main_thread(app, move |app| {
        if let Some(existing) = app.get_webview_window(&label) {
            let _ = existing.show();
            windows::focus_window(&existing);
            return Ok(());
        }
        let url = format!(
            "index.html?popup=screenshot-pin-edit&id={id}&invert={}",
            if invert { 1 } else { 0 }
        );
        let win = WebviewWindowBuilder::new(&app, &label, WebviewUrl::App(url.into()))
            .title("Kira Pin Edit")
            .decorations(true)
            .resizable(true)
            .maximizable(false)
            .minimizable(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .shadow(true)
            .visible(false)
            .build()
            .map_err(|e| format!("创建贴图编辑窗口失败: {e}"))?;
        if let Err(err) = win.set_position(PhysicalPosition::new(x, y)) {
            crate::exit_log::exit_log(&format!("[截图] 定位贴图编辑窗口失败 {label}: {err}"));
        }
        if let Err(err) = win.set_size(PhysicalSize::new(width.max(1), height.max(1))) {
            crate::exit_log::exit_log(&format!("[截图] 设置贴图编辑窗口尺寸失败 {label}: {err}"));
        }
        win.show()
            .map_err(|e| format!("显示贴图编辑窗口失败: {e}"))?;
        windows::focus_window(&win);
        Ok(())
    })?
}
