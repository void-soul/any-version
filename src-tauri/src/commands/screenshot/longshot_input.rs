//! 手动滚动长截图的全局输入监听：低级鼠标钩子检测选区内的向下滚轮，
//! 低级键盘钩子检测 Enter（完成）与 Esc（取消）。钩子回调只登记原子状态，
//! 由长截图工作线程泵消息轮询，退出时 `Drop` 卸载钩子。
#![cfg(windows)]

use std::sync::atomic::{AtomicI32, AtomicU32, AtomicU8, Ordering};

use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_ESCAPE, VK_RETURN};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, EnumWindows, GetWindowLongW, GetWindowRect, IsIconic,
    IsWindowVisible, PeekMessageW, SetForegroundWindow, SetWindowsHookExW, TranslateMessage,
    UnhookWindowsHookEx, GWL_EXSTYLE, HHOOK, KBDLLHOOKSTRUCT, MSG, MSLLHOOKSTRUCT, PM_REMOVE,
    WH_KEYBOARD_LL, WH_MOUSE_LL, WM_KEYDOWN, WM_MOUSEWHEEL, WM_SYSKEYDOWN, WS_EX_TOOLWINDOW,
    WS_EX_TRANSPARENT,
};

const ACTION_NONE: u8 = 0;
const ACTION_FINISH: u8 = 1;
const ACTION_CANCEL: u8 = 2;

static WHEEL_SEQ: AtomicU32 = AtomicU32::new(0);
static KEY_ACTION: AtomicU8 = AtomicU8::new(ACTION_NONE);
static REGION_LEFT: AtomicI32 = AtomicI32::new(0);
static REGION_TOP: AtomicI32 = AtomicI32::new(0);
static REGION_RIGHT: AtomicI32 = AtomicI32::new(0);
static REGION_BOTTOM: AtomicI32 = AtomicI32::new(0);

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && wparam as u32 == WM_MOUSEWHEEL && lparam != 0 {
        let info = &*(lparam as *const MSLLHOOKSTRUCT);
        let delta = ((info.mouseData >> 16) as u16 as i16) as i32;
        let x = info.pt.x;
        let y = info.pt.y;
        let inside = x >= REGION_LEFT.load(Ordering::Relaxed)
            && x < REGION_RIGHT.load(Ordering::Relaxed)
            && y >= REGION_TOP.load(Ordering::Relaxed)
            && y < REGION_BOTTOM.load(Ordering::Relaxed);
        if delta < 0 && inside {
            WHEEL_SEQ.fetch_add(1, Ordering::SeqCst);
        }
    }
    CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
}

unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && lparam != 0 && (wparam as u32 == WM_KEYDOWN || wparam as u32 == WM_SYSKEYDOWN) {
        let info = &*(lparam as *const KBDLLHOOKSTRUCT);
        let vk = info.vkCode as u16;
        if vk == VK_RETURN {
            let _ = KEY_ACTION.compare_exchange(
                ACTION_NONE,
                ACTION_FINISH,
                Ordering::SeqCst,
                Ordering::SeqCst,
            );
            return 1;
        }
        if vk == VK_ESCAPE {
            let _ = KEY_ACTION.compare_exchange(
                ACTION_NONE,
                ACTION_CANCEL,
                Ordering::SeqCst,
                Ordering::SeqCst,
            );
            return 1;
        }
    }
    CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
}

/// 已安装的鼠标/键盘低级钩子；Drop 时卸载并清理全局状态。
pub(super) struct InputHooks {
    mouse: HHOOK,
    keyboard: HHOOK,
}

impl InputHooks {
    /// 安装钩子并限定滚轮捕捉区域（虚拟屏幕物理像素坐标）。
    pub fn install(left: i32, top: i32, width: u32, height: u32) -> Result<Self, String> {
        REGION_LEFT.store(left, Ordering::Relaxed);
        REGION_TOP.store(top, Ordering::Relaxed);
        REGION_RIGHT.store(left.saturating_add(width as i32), Ordering::Relaxed);
        REGION_BOTTOM.store(top.saturating_add(height as i32), Ordering::Relaxed);
        WHEEL_SEQ.store(0, Ordering::SeqCst);
        KEY_ACTION.store(ACTION_NONE, Ordering::SeqCst);
        let module = unsafe { GetModuleHandleW(std::ptr::null()) };
        let mouse = unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), module, 0) };
        if mouse.is_null() {
            return Err(format!(
                "安装鼠标滚轮监听失败: {}",
                std::io::Error::last_os_error()
            ));
        }
        let keyboard = unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), module, 0) };
        if keyboard.is_null() {
            let err = std::io::Error::last_os_error();
            unsafe {
                UnhookWindowsHookEx(mouse);
            }
            return Err(format!("安装长截图按键监听失败: {err}"));
        }
        Ok(Self { mouse, keyboard })
    }

    pub fn wheel_seq(&self) -> u32 {
        WHEEL_SEQ.load(Ordering::SeqCst)
    }

    pub fn finish_requested(&self) -> bool {
        KEY_ACTION.load(Ordering::SeqCst) == ACTION_FINISH
    }

    pub fn cancel_requested(&self) -> bool {
        KEY_ACTION.load(Ordering::SeqCst) == ACTION_CANCEL
    }

    /// 泵出当前线程消息队列，让系统把低级钩子事件回调到本线程。
    pub fn pump(&self) {
        let mut msg: MSG = unsafe { std::mem::zeroed() };
        loop {
            let has = unsafe { PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) };
            if has == 0 {
                break;
            }
            unsafe {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}

impl Drop for InputHooks {
    fn drop(&mut self) {
        unsafe {
            UnhookWindowsHookEx(self.mouse);
            UnhookWindowsHookEx(self.keyboard);
        }
        KEY_ACTION.store(ACTION_NONE, Ordering::SeqCst);
    }
}

/// 把前台焦点交给指定屏幕坐标下的顶层窗口（不移动鼠标），让手动滚轮作用于目标窗口。
/// 按 Z 序从上往下找第一个可见、未最小化、非工具窗/非透明穿透且包含该点的窗口，
/// 这样全屏透明穿透的截图浮层与进度条（均排除出捕获）不会被当成目标。
pub(super) fn focus_window_under_point(x: i32, y: i32) {
    struct Search {
        x: i32,
        y: i32,
        found: isize,
    }
    unsafe extern "system" fn find_at_point(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let search = &mut *(lparam as *mut Search);
        if IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
            return 1;
        }
        let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        if (ex_style & (WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT)) != 0 {
            return 1;
        }
        let mut rect: RECT = std::mem::zeroed();
        if GetWindowRect(hwnd, &mut rect) == 0 {
            return 1;
        }
        if search.x >= rect.left
            && search.x < rect.right
            && search.y >= rect.top
            && search.y < rect.bottom
        {
            search.found = hwnd as isize;
            return 0;
        }
        1
    }
    let mut search = Search { x, y, found: 0 };
    unsafe {
        EnumWindows(Some(find_at_point), &mut search as *mut _ as LPARAM);
    }
    if search.found != 0 {
        unsafe {
            let _ = SetForegroundWindow(search.found as HWND);
        }
    }
}
