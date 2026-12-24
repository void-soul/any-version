//! Windows 桌面宿主挂接：把组件窗口挂到桌面的交互宿主 `SHELLDLL_DefView` 下。
//!
//! Win+D /「显示桌面」只切换顶层窗口的前台与显示状态；挂接为桌面原生子窗口后，
//! 组件随桌面窗口树一起保留，不再依赖轮询唤醒。Explorer 重启后宿主句柄会变化，
//! 由后台巡查触发重新定位与挂接。
#[cfg(windows)]
mod platform {
    use std::ffi::c_void;

    use windows_sys::Win32::Foundation::{HWND, LPARAM, POINT};
    use windows_sys::Win32::Graphics::Gdi::MapWindowPoints;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, FindWindowExW, FindWindowW, GetClassNameW, GetParent, GetWindowLongPtrW,
        IsWindow, IsWindowVisible, SendMessageTimeoutW, SetParent, SetWindowLongPtrW, SetWindowPos,
        GWL_EXSTYLE, GWL_STYLE, HWND_TOP, SMTO_ABORTIFHUNG, SWP_FRAMECHANGED, SWP_NOACTIVATE,
        SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, WS_BORDER, WS_CAPTION, WS_CHILD,
        WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_DLGFRAME, WS_EX_APPWINDOW, WS_EX_TOPMOST, WS_MAXIMIZE,
        WS_MAXIMIZEBOX, WS_MINIMIZE, WS_MINIMIZEBOX, WS_POPUP, WS_SYSMENU, WS_TABSTOP,
        WS_THICKFRAME,
    };

    fn wide(value: &str) -> Vec<u16> {
        value.encode_utf16().chain(std::iter::once(0)).collect()
    }

    struct DefViewSearch {
        def_view: HWND,
    }

    unsafe extern "system" fn enum_find_def_view(hwnd: HWND, lparam: LPARAM) -> i32 {
        let state = &mut *(lparam as *mut DefViewSearch);
        let def_view = FindWindowExW(
            hwnd,
            std::ptr::null_mut(),
            wide("SHELLDLL_DefView").as_ptr(),
            std::ptr::null(),
        );
        if !def_view.is_null() {
            state.def_view = def_view;
            return 0;
        }
        1
    }

    fn class_name(hwnd: HWND) -> String {
        let mut buf = [0u16; 64];
        let len = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        if len <= 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..len as usize])
    }

    /// 查找桌面交互宿主 `SHELLDLL_DefView`：兼容 Progman 直接子窗口与 WorkerW 承载两种层级。
    pub fn find_desktop_host() -> Option<HWND> {
        let progman = unsafe { FindWindowW(wide("Progman").as_ptr(), std::ptr::null()) };
        if !progman.is_null() {
            let def_view = unsafe {
                FindWindowExW(
                    progman,
                    std::ptr::null_mut(),
                    wide("SHELLDLL_DefView").as_ptr(),
                    std::ptr::null(),
                )
            };
            if !def_view.is_null() {
                return Some(def_view);
            }
        }
        let mut state = DefViewSearch {
            def_view: std::ptr::null_mut(),
        };
        unsafe {
            EnumWindows(
                Some(enum_find_def_view),
                &mut state as *mut DefViewSearch as isize,
            );
        }
        if state.def_view.is_null() {
            None
        } else {
            Some(state.def_view)
        }
    }

    /// 桌面图标列表视图（`SHELLDLL_DefView` 下的 `SysListView32` / `FolderView`）。
    pub fn find_desktop_list_view() -> Option<HWND> {
        let def_view = find_desktop_host()?;
        let list_view = unsafe {
            FindWindowExW(
                def_view,
                std::ptr::null_mut(),
                wide("SysListView32").as_ptr(),
                wide("FolderView").as_ptr(),
            )
        };
        if list_view.is_null() {
            None
        } else {
            Some(list_view)
        }
    }

    /// 可见的桌面图标列表里是否有选中项；查询失败时按「有」处理，避免误切换组件。
    pub fn desktop_icon_selected() -> bool {
        const LVM_GETSELECTEDCOUNT: u32 = 0x1000 + 50;
        let Some(list_view) = find_desktop_list_view() else {
            return false;
        };
        if unsafe { IsWindowVisible(list_view) } == 0 {
            return false;
        }
        let mut count = 0usize;
        let answered = unsafe {
            SendMessageTimeoutW(
                list_view,
                LVM_GETSELECTEDCOUNT,
                0,
                0,
                SMTO_ABORTIFHUNG,
                300,
                &mut count,
            )
        };
        answered == 0 || count > 0
    }

    pub fn is_window(hwnd: HWND) -> bool {
        !hwnd.is_null() && unsafe { IsWindow(hwnd) != 0 }
    }

    pub fn parent(hwnd: HWND) -> HWND {
        unsafe { GetParent(hwnd) }
    }

    /// 组件窗口当前是否已挂接在有效的 `SHELLDLL_DefView` 下。
    pub fn is_attached(hwnd: HWND) -> bool {
        let parent = parent(hwnd);
        is_window(parent) && class_name(parent) == "SHELLDLL_DefView"
    }

    /// 把顶层组件窗口转为桌面宿主的原生子窗口；返回是否已成功挂接。
    ///
    /// 先切换 `WS_CHILD` 并去掉标题栏/边框/弹出样式，再 `SetParent` 到桌面宿主，
    /// 最后以不激活方式刷新框架并置于宿主子窗口顶部（高于隐藏的图标列表视图）。
    pub fn attach_to_desktop(hwnd: HWND) -> bool {
        if !is_window(hwnd) {
            return false;
        }
        if is_attached(hwnd) {
            return true;
        }
        let Some(host) = find_desktop_host() else {
            return false;
        };
        unsafe {
            let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
            let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
            let strip = WS_POPUP
                | WS_CAPTION
                | WS_THICKFRAME
                | WS_SYSMENU
                | WS_MINIMIZEBOX
                | WS_MAXIMIZEBOX
                | WS_MINIMIZE
                | WS_MAXIMIZE
                | WS_BORDER
                | WS_DLGFRAME;
            let child_style =
                (style & !strip) | WS_CHILD | WS_CLIPSIBLINGS | WS_CLIPCHILDREN | WS_TABSTOP;
            let child_ex = ex_style & !(WS_EX_APPWINDOW | WS_EX_TOPMOST);
            SetWindowLongPtrW(hwnd, GWL_STYLE, child_style as isize);
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, child_ex as isize);
            SetParent(hwnd, host);
            if GetParent(hwnd) != host {
                SetWindowLongPtrW(hwnd, GWL_STYLE, style as isize);
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex_style as isize);
                SetWindowPos(
                    hwnd,
                    HWND_TOP,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER | SWP_FRAMECHANGED,
                );
                return false;
            }
            SetWindowPos(
                hwnd,
                HWND_TOP,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
        true
    }

    /// 把屏幕物理像素矩形换算为宿主客户区坐标并定位子窗口；`show` 为真时同时显示。
    pub fn place_child(
        hwnd: HWND,
        screen_x: i32,
        screen_y: i32,
        width: u32,
        height: u32,
        show: bool,
    ) -> bool {
        if !is_window(hwnd) || !is_attached(hwnd) {
            return false;
        }
        let host = parent(hwnd);
        let mut point = POINT {
            x: screen_x,
            y: screen_y,
        };
        unsafe {
            MapWindowPoints(std::ptr::null_mut::<c_void>(), host, &mut point, 1);
        }
        let mut flags = SWP_NOACTIVATE;
        if show {
            flags |= SWP_SHOWWINDOW;
        }
        unsafe {
            SetWindowPos(
                hwnd,
                HWND_TOP,
                point.x,
                point.y,
                width.max(1) as i32,
                height.max(1) as i32,
                flags,
            ) != 0
        }
    }
}

#[cfg(windows)]
pub use platform::*;
