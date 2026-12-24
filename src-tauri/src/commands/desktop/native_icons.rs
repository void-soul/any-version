//! 系统原生桌面图标显隐（仅 Windows）：默认有组件时隐藏，可设置为与组件同时显示。
//!
//! 通过找到桌面图标列表视图窗口 `SHELLDLL_DefView` 下的 `SysListView32` 并调用
//! `ShowWindow` 实现隐藏/恢复；Explorer 重启后由后台巡查线程重新隐藏，
//! 应用退出或桌面模块被禁用时恢复显示。
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use super::models::DesktopLayout;

static HIDDEN_BY_APP: AtomicBool = AtomicBool::new(false);
static WATCHER_RUNNING: AtomicBool = AtomicBool::new(false);
/// 串行化隐藏/恢复与巡查重新隐藏，避免恢复刚完成又被巡查线程隐藏。
static STATE_LOCK: Mutex<()> = Mutex::new(());

pub fn is_hidden_by_app() -> bool {
    HIDDEN_BY_APP.load(Ordering::SeqCst)
}

#[cfg(windows)]
mod platform {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        IsWindowVisible, ShowWindow, SW_HIDE, SW_SHOW,
    };

    use super::super::host::find_desktop_list_view;

    /// 设置系统桌面图标显隐；找不到桌面图标视图时返回错误。
    pub fn apply_visible(visible: bool) -> Result<(), String> {
        let list_view =
            find_desktop_list_view().ok_or_else(|| "未找到系统桌面图标视图".to_string())?;
        unsafe {
            ShowWindow(list_view, if visible { SW_SHOW } else { SW_HIDE });
            let is_visible = IsWindowVisible(list_view) != 0;
            if is_visible != visible {
                return Err("切换系统桌面图标显示状态失败".to_string());
            }
        }
        Ok(())
    }

    /// 巡查：若被应用隐藏后图标重新出现（如 Explorer 重启），重新隐藏。
    pub fn reapply_hidden() {
        unsafe {
            if let Some(list_view) = find_desktop_list_view() {
                if IsWindowVisible(list_view) != 0 {
                    ShowWindow(list_view, SW_HIDE);
                }
            }
        }
    }
}

#[cfg(not(windows))]
mod platform {
    pub fn apply_visible(_visible: bool) -> Result<(), String> {
        Err("隐藏系统桌面图标仅支持 Windows".to_string())
    }

    pub fn reapply_hidden() {}
}

fn reapply_if_hidden() {
    let _guard = STATE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if HIDDEN_BY_APP.load(Ordering::SeqCst) {
        platform::reapply_hidden();
    }
}

/// 图标被应用隐藏，或有组件挂在桌面上时都需要巡查：Explorer 重启会让两者失效。
fn watch_needed() -> bool {
    HIDDEN_BY_APP.load(Ordering::SeqCst) || super::runtime::is_active()
}

/// 启动后台巡查线程（已在运行时忽略）。
pub fn ensure_watcher() {
    if WATCHER_RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(|| {
        while watch_needed() {
            std::thread::sleep(std::time::Duration::from_secs(3));
            reapply_if_hidden();
            super::runtime::recover_host_if_needed();
        }
        WATCHER_RUNNING.store(false, Ordering::SeqCst);
        if watch_needed() {
            ensure_watcher();
        }
    });
}

/// 隐藏系统桌面图标（记录由应用隐藏，供退出/模块禁用时恢复）。
pub fn hide_native_icons() -> Result<(), String> {
    {
        let _guard = STATE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        platform::apply_visible(false)?;
        HIDDEN_BY_APP.store(true, Ordering::SeqCst);
    }
    ensure_watcher();
    Ok(())
}

/// 退出或禁用模块时恢复系统桌面图标（仅当之前由应用隐藏）。
pub fn restore_if_hidden() {
    let _guard = STATE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if !HIDDEN_BY_APP.swap(false, Ordering::SeqCst) {
        return;
    }
    if let Err(err) = platform::apply_visible(true) {
        crate::exit_log::exit_log(&format!("[desktop] 恢复系统桌面图标失败: {err}"));
    }
}

/// 恢复系统桌面图标并确保清零隐藏标记。
pub fn show_native_icons() -> Result<(), String> {
    let _guard = STATE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    HIDDEN_BY_APP.store(false, Ordering::SeqCst);
    platform::apply_visible(true)
}

/// 桌面组件功能开启且存在组件时隐藏系统桌面图标（即使所有组件当前被隐藏也保持隐藏）；
/// 关闭功能、没有任何组件或设置为同时显示时恢复系统桌面。
pub fn should_hide_native_icons(layout: &DesktopLayout) -> bool {
    layout.enabled && !layout.show_native_icons && !layout.widgets.is_empty()
}

/// 按布局应用原生图标显隐，返回失败原因供调用方决定是否回滚。
pub fn try_apply_for_layout(layout: &DesktopLayout) -> Result<(), String> {
    if should_hide_native_icons(layout) {
        return hide_native_icons();
    }
    restore_if_hidden();
    Ok(())
}

/// 按布局应用原生图标显隐（失败只记日志，不影响组件）。
pub fn apply_for_layout(layout: &DesktopLayout) {
    if let Err(err) = try_apply_for_layout(layout) {
        crate::exit_log::exit_log(&format!("[desktop] 隐藏系统桌面图标失败: {err}"));
    }
}
