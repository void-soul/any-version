//! 桌面组件后台行为：
//! - 双击桌面空白：显示/隐藏所有桌面组件（鼠标钩子直接投递主线程，无周期轮询）；
//! - Win+D 不再需要后台恢复：组件窗口是桌面宿主的原生子窗口，随桌面保留。
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::time::Duration;

use tauri::AppHandle;

use super::models::DesktopLayout;

static APP: OnceLock<AppHandle> = OnceLock::new();
static ACTIVE: AtomicBool = AtomicBool::new(false);
static STARTED: AtomicBool = AtomicBool::new(false);

/// 按布局同步后台行为是否启用：功能开启且存在组件时启用，便于双击桌面空白切换。
pub fn sync(app: &AppHandle, layout: &DesktopLayout) {
    let active = layout.enabled && !layout.widgets.is_empty();
    if active {
        let _ = APP.set(app.clone());
    }
    ACTIVE.store(active, Ordering::SeqCst);
    if active {
        ensure_started();
        // 与原桌面内容同时显示时图标没有被隐藏，巡查线程不会由隐藏动作带起，这里统一启动。
        super::native_icons::ensure_watcher();
    }
}

/// 桌面上是否有需要维护的组件。
pub fn is_active() -> bool {
    ACTIVE.load(Ordering::SeqCst)
}

/// 模块禁用或应用退出时停止后台行为。
pub fn stop() {
    ACTIVE.store(false, Ordering::SeqCst);
}

/// 原生图标巡查线程在桌面宿主（Explorer）变化时调用，检查并恢复组件窗口挂接。
pub fn recover_host_if_needed() {
    if !ACTIVE.load(Ordering::SeqCst) {
        return;
    }
    if let Some(app) = APP.get() {
        if let Err(err) = super::display::sync_display_if_changed(app) {
            crate::exit_log::exit_log(&format!("[desktop] 显示环境变化适配失败: {err}"));
        }
        super::windows::recover_widget_host_if_needed(app);
    }
}

fn ensure_started() {
    if STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    #[cfg(windows)]
    {
        let spawned = std::thread::Builder::new()
            .name("desktop-mouse-hook".into())
            .spawn(platform::mouse_hook_loop)
            .is_ok();
        if !spawned {
            STARTED.store(false, Ordering::SeqCst);
            crate::exit_log::exit_log("[desktop] 启动桌面双击鼠标钩子线程失败");
        }
    }
    #[cfg(not(windows))]
    {
        STARTED.store(false, Ordering::SeqCst);
    }
}

/// 钩子回调必须立即返回，因此「是否双击在图标上」放到独立线程里查询。
#[cfg(windows)]
fn dispatch_toggle() {
    std::thread::spawn(|| {
        // 双击图标是在打开文件：单击空白会清空选中项，仍有选中项说明点的是图标。
        if !super::host::desktop_icon_selected() {
            toggle_on_main();
        }
    });
}

#[cfg(windows)]
fn toggle_on_main() {
    let Some(app) = APP.get() else {
        return;
    };
    let app = app.clone();
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if !ACTIVE.load(Ordering::SeqCst) {
            return;
        }
        if let Err(err) = super::commands::toggle_all_widgets_from_hook(&handle) {
            crate::exit_log::exit_log(&format!("[desktop] 双击桌面切换组件显隐失败: {err}"));
        }
    });
}

#[cfg(windows)]
mod platform {
    use super::*;
    use std::sync::Mutex;
    use std::time::Instant;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, GetClassNameW, GetMessageW, GetSystemMetrics, SetWindowsHookExW,
        UnhookWindowsHookEx, WindowFromPoint, MSG, MSLLHOOKSTRUCT, SM_CXDOUBLECLK, SM_CYDOUBLECLK,
        WH_MOUSE_LL, WM_LBUTTONDOWN,
    };

    static LAST_CLICK: Mutex<Option<(Instant, i32, i32)>> = Mutex::new(None);

    pub fn mouse_hook_loop() {
        unsafe {
            let module = GetModuleHandleW(std::ptr::null());
            let hook = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), module, 0);
            if hook.is_null() {
                STARTED.store(false, Ordering::SeqCst);
                crate::exit_log::exit_log("[desktop] 安装桌面双击鼠标钩子失败");
                return;
            }
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {}
            UnhookWindowsHookEx(hook);
        }
    }

    unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code >= 0 && wparam as u32 == WM_LBUTTONDOWN && ACTIVE.load(Ordering::SeqCst) {
            let info = &*(lparam as *const MSLLHOOKSTRUCT);
            note_desktop_click(info.pt);
        }
        CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
    }

    fn note_desktop_click(pt: POINT) {
        let mut guard = LAST_CLICK.lock().unwrap_or_else(|e| e.into_inner());
        if !is_desktop_blank(pt) {
            *guard = None;
            return;
        }
        let now = Instant::now();
        let is_double = match *guard {
            Some((last_at, last_x, last_y)) => {
                let max_interval =
                    Duration::from_millis(u64::from(unsafe { GetDoubleClickTime() }));
                let (max_dx, max_dy) = unsafe {
                    (
                        GetSystemMetrics(SM_CXDOUBLECLK).max(1),
                        GetSystemMetrics(SM_CYDOUBLECLK).max(1),
                    )
                };
                now.duration_since(last_at) <= max_interval
                    && (pt.x - last_x).abs() <= max_dx
                    && (pt.y - last_y).abs() <= max_dy
            }
            None => false,
        };
        if is_double {
            *guard = None;
            drop(guard);
            dispatch_toggle();
        } else {
            *guard = Some((now, pt.x, pt.y));
        }
    }

    fn is_desktop_blank(pt: POINT) -> bool {
        let hwnd: HWND = unsafe { WindowFromPoint(pt) };
        if hwnd.is_null() {
            return false;
        }
        let mut buf = [0u16; 64];
        let len = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        if len <= 0 {
            return false;
        }
        let class = String::from_utf16_lossy(&buf[..len as usize]);
        matches!(
            class.as_str(),
            "Progman" | "WorkerW" | "SHELLDLL_DefView" | "SysListView32"
        )
    }
}
