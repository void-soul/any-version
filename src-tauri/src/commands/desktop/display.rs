//! 主显示器工作区与 DPI 缩放变化检测：由桌面后台巡查周期调用，变化时按锚点重排并同步窗口。
use std::sync::{Mutex, MutexGuard};

use tauri::{AppHandle, Emitter};

use super::models::ScreenBounds;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DisplayContext {
    pub bounds: ScreenBounds,
    pub scale_factor: f64,
}

static LAST_CONTEXT: Mutex<Option<DisplayContext>> = Mutex::new(None);
static SYNC_LOCK: Mutex<()> = Mutex::new(());

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

fn valid_scale(value: f64) -> f64 {
    if value.is_finite() && value > 0.0 {
        value
    } else {
        1.0
    }
}

/// 读取主显示器真实显示上下文；查询不到显示器时返回 None（切换分辨率的瞬间不拿假回退值误判）。
pub fn current_context(app: &AppHandle) -> Option<DisplayContext> {
    let monitor = app.primary_monitor().ok().flatten()?;
    let area = monitor.work_area();
    Some(DisplayContext {
        bounds: ScreenBounds {
            x: area.position.x,
            y: area.position.y,
            width: area.size.width.max(1),
            height: area.size.height.max(1),
        },
        scale_factor: valid_scale(monitor.scale_factor()),
    })
}

/// 记录已应用到窗口的当前显示上下文（启动恢复或手动恢复完成后调用，避免巡查重复适配）。
pub fn note_context(bounds: ScreenBounds, scale_factor: f64) {
    *lock(&LAST_CONTEXT) = Some(DisplayContext {
        bounds,
        scale_factor: valid_scale(scale_factor),
    });
}

/// 检测显示上下文是否变化；变化时先持久化适配后的布局，再移动窗口、广播布局事件。
/// 窗口应用失败时不更新 `LAST_CONTEXT`，下一轮巡查会继续重试。
pub fn sync_display_if_changed(app: &AppHandle) -> Result<bool, String> {
    if !crate::runtime_tasks::is_enabled("desktop") {
        return Ok(false);
    }
    let Some(current) = current_context(app) else {
        return Ok(false);
    };
    if *lock(&LAST_CONTEXT) == Some(current) {
        return Ok(false);
    }
    let _sync_guard = lock(&SYNC_LOCK);
    if *lock(&LAST_CONTEXT) == Some(current) {
        return Ok(false);
    }

    let previous = *lock(&LAST_CONTEXT);
    let layout = super::layout::load_and_persist_prepared(&current.bounds, current.scale_factor);
    super::windows::apply_layout_windows(app, &layout)?;
    super::runtime::sync(app, &layout);
    if let Err(err) = app.emit("desktop-layout-updated", &layout) {
        crate::exit_log::exit_log(&format!("[desktop] 广播显示适配后的布局失败: {err}"));
    }
    *lock(&LAST_CONTEXT) = Some(current);
    crate::exit_log::exit_log(&format!(
        "[desktop] 显示区域或缩放变化，重新适配组件布局: {:?} -> {}x{}@({},{}) scale={:.2}",
        previous.map(|p| (p.bounds.width, p.bounds.height, p.scale_factor)),
        current.bounds.width,
        current.bounds.height,
        current.bounds.x,
        current.bounds.y,
        current.scale_factor
    ));
    Ok(true)
}
