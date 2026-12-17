//! 抓屏与显示器/窗口枚举。
//!
//! 抓屏优先走 WGC（`wgc` 模块，可捕获硬件叠加层/视频画面）；
//! 系统不支持或初始化失败时回退 GDI `BitBlt(SRCCOPY | CAPTUREBLT)`。
//! 坐标均为物理像素，进程需处于 Per-Monitor DPI Aware（Tauri 主程序默认如此）。
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MonitorInfo {
    pub index: usize,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub primary: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WindowRect {
    pub title: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// 抓取全部显示器的一帧画面：每个显示器一张 PNG，同时附带可吸附窗口矩形。
pub fn capture_all() -> Result<(Vec<MonitorInfo>, Vec<Vec<u8>>, Vec<WindowRect>), String> {
    let monitors = enumerate_monitors()?;
    capture_monitors(monitors)
}

/// 枚举当前所有显示器（供提前准备浮层窗口与抓屏并行执行）。
pub fn list_monitors() -> Result<Vec<MonitorInfo>, String> {
    enumerate_monitors()
}

/// 抓取指定显示器的画面并编码为 PNG，同时附带可吸附窗口矩形。
pub fn capture_monitors(
    monitors: Vec<MonitorInfo>,
) -> Result<(Vec<MonitorInfo>, Vec<Vec<u8>>, Vec<WindowRect>), String> {
    use std::time::Instant;
    let total_started = Instant::now();
    let mut frames = Vec::with_capacity(monitors.len());
    for monitor in &monitors {
        let monitor_started = Instant::now();
        let (rgba, source) = capture_monitor_bgra(monitor)?;
        let capture_ms = monitor_started.elapsed().as_millis();
        let png = encode_png_fast(rgba, monitor.width, monitor.height)?;
        let total_ms = monitor_started.elapsed().as_millis();
        crate::exit_log::exit_log(&format!(
            "[截图] 抓屏阶段 monitor={} 尺寸={}x{} 来源={} 抓取={}ms PNG编码={}ms PNG字节={}",
            monitor.index,
            monitor.width,
            monitor.height,
            source,
            capture_ms,
            total_ms.saturating_sub(capture_ms),
            png.len()
        ));
        frames.push(png);
    }
    let windows_started = Instant::now();
    let windows = enumerate_windows();
    crate::exit_log::exit_log(&format!(
        "[截图] 抓屏阶段 窗口枚举={}ms 数量={} 抓屏总计={}ms",
        windows_started.elapsed().as_millis(),
        windows.len(),
        total_started.elapsed().as_millis()
    ));
    Ok((monitors, frames, windows))
}

/// 记录当前前台窗口句柄（在创建截图浮层前调用，供录制结束后还焦使用）。
#[cfg(windows)]
pub fn foreground_window() -> isize {
    use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_null() {
        0
    } else {
        hwnd as isize
    }
}

#[cfg(not(windows))]
pub fn foreground_window() -> isize {
    0
}

/// 抓取一个显示器，返回 RGBA 像素（长度 = width * height * 4）。
pub fn capture_monitor(monitor: &MonitorInfo) -> Result<Vec<u8>, String> {
    capture_monitor_bgra(monitor).map(|(rgba, _)| rgba)
}

/// 抓取一个显示器并标明实际来源（`WGC` 或 `GDI`），供阶段耗时日志记录。
fn capture_monitor_bgra(monitor: &MonitorInfo) -> Result<(Vec<u8>, &'static str), String> {
    #[cfg(windows)]
    match super::wgc::capture_monitor(monitor) {
        Ok(rgba) => return Ok((rgba, "WGC")),
        Err(err) => crate::exit_log::exit_log(&format!(
            "[截图] WGC 抓屏失败，回退 GDI monitor={}: {err}",
            monitor.index
        )),
    }
    let width = monitor.width as i32;
    let height = monitor.height as i32;
    let mut bgra = capture_rect_bgra(monitor.x, monitor.y, width, height)?;
    bgra_to_rgba(&mut bgra);
    Ok((bgra, "GDI"))
}

/// BGRA（GDI 输出，alpha 通道不可信）转 RGBA，alpha 固定为 255。
pub fn bgra_to_rgba(bgra: &mut [u8]) {
    for px in bgra.chunks_exact_mut(4) {
        px.swap(0, 2);
        px[3] = 255;
    }
}

/// 把 RGBA 像素编码为 PNG。
pub fn encode_png(rgba: Vec<u8>, width: u32, height: u32) -> Result<Vec<u8>, String> {
    let image = image::RgbaImage::from_raw(width, height, rgba)
        .ok_or_else(|| "像素数据长度与尺寸不匹配".to_string())?;
    let mut buf = std::io::Cursor::new(Vec::new());
    image
        .write_to(&mut buf, image::ImageFormat::Png)
        .map_err(|e| format!("PNG 编码失败: {e}"))?;
    Ok(buf.into_inner())
}

/// 抓屏会话帧用的快速 PNG 编码：仍然是无损 PNG，只是用更快的压缩档位，
/// 避免 4K 帧在热键路径上耗时过长（前端只读一次就丢弃，体积略大无妨）。
pub fn encode_png_fast(rgba: Vec<u8>, width: u32, height: u32) -> Result<Vec<u8>, String> {
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    use image::ImageEncoder;
    let expected = (width as usize) * (height as usize) * 4;
    if rgba.len() != expected || width == 0 || height == 0 {
        return Err("像素数据长度与尺寸不匹配".to_string());
    }
    let mut buf = Vec::new();
    let encoder = PngEncoder::new_with_quality(&mut buf, CompressionType::Fast, FilterType::Sub);
    encoder
        .write_image(&rgba, width, height, image::ExtendedColorType::Rgba8)
        .map_err(|e| format!("PNG 编码失败: {e}"))?;
    Ok(buf)
}

#[cfg(windows)]
fn capture_rect_bgra(x: i32, y: i32, width: i32, height: i32) -> Result<Vec<u8>, String> {
    use windows_sys::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC,
        GetDIBits, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CAPTUREBLT,
        DIB_RGB_COLORS, SRCCOPY,
    };
    if width <= 0 || height <= 0 {
        return Err("显示器尺寸无效".to_string());
    }
    unsafe {
        let screen = GetDC(std::ptr::null_mut());
        if screen.is_null() {
            return Err("获取屏幕 DC 失败".to_string());
        }
        let mem = CreateCompatibleDC(screen);
        if mem.is_null() {
            ReleaseDC(std::ptr::null_mut(), screen);
            return Err("创建内存 DC 失败".to_string());
        }
        let bmp = CreateCompatibleBitmap(screen, width, height);
        if bmp.is_null() {
            DeleteDC(mem);
            ReleaseDC(std::ptr::null_mut(), screen);
            return Err("创建兼容位图失败".to_string());
        }
        let old = SelectObject(mem, bmp);
        let copied = BitBlt(mem, 0, 0, width, height, screen, x, y, SRCCOPY | CAPTUREBLT);
        SelectObject(mem, old);
        let mut buf = vec![0u8; (width as usize) * (height as usize) * 4];
        let mut bmi: BITMAPINFO = std::mem::zeroed();
        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = width;
        bmi.bmiHeader.biHeight = -height; // top-down
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB;
        let lines = if copied != 0 {
            GetDIBits(
                mem,
                bmp,
                0,
                height as u32,
                buf.as_mut_ptr() as *mut _,
                &mut bmi,
                DIB_RGB_COLORS,
            )
        } else {
            0
        };
        DeleteObject(bmp);
        DeleteDC(mem);
        ReleaseDC(std::ptr::null_mut(), screen);
        if copied == 0 {
            return Err("屏幕抓取失败（BitBlt）".to_string());
        }
        if lines == 0 {
            return Err("读取屏幕像素失败（GetDIBits）".to_string());
        }
        Ok(buf)
    }
}

#[cfg(not(windows))]
fn capture_rect_bgra(_x: i32, _y: i32, _width: i32, _height: i32) -> Result<Vec<u8>, String> {
    Err("截图功能仅支持 Windows".to_string())
}

#[cfg(windows)]
fn enumerate_monitors() -> Result<Vec<MonitorInfo>, String> {
    use windows_sys::Win32::Foundation::{BOOL, LPARAM, RECT};
    use windows_sys::Win32::Graphics::Gdi::{
        EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::MONITORINFOF_PRIMARY;
    type Raw = (i32, i32, u32, u32, bool);

    unsafe extern "system" fn callback(
        hmon: HMONITOR,
        _hdc: HDC,
        _clip: *mut RECT,
        lparam: LPARAM,
    ) -> BOOL {
        let out = &mut *(lparam as *mut Vec<Raw>);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(hmon, &mut mi) != 0 {
            let r = mi.rcMonitor;
            let w = (r.right - r.left).max(0) as u32;
            let h = (r.bottom - r.top).max(0) as u32;
            if w > 0 && h > 0 {
                out.push((
                    r.left,
                    r.top,
                    w,
                    h,
                    (mi.dwFlags & MONITORINFOF_PRIMARY) != 0,
                ));
            }
        }
        1
    }

    let mut raw: Vec<Raw> = Vec::new();
    let ok = unsafe {
        EnumDisplayMonitors(
            std::ptr::null_mut(),
            std::ptr::null(),
            Some(callback),
            &mut raw as *mut _ as LPARAM,
        )
    };
    if ok == 0 || raw.is_empty() {
        return Err("未找到可用显示器".to_string());
    }
    // 主显示器优先，其余按坐标排序，保证显示器序号在多显示器下稳定。
    raw.sort_by_key(|(x, y, _, _, primary)| (!*primary, *x, *y));
    Ok(raw
        .into_iter()
        .enumerate()
        .map(|(index, (x, y, width, height, primary))| MonitorInfo {
            index,
            x,
            y,
            width,
            height,
            primary,
        })
        .collect())
}

#[cfg(not(windows))]
fn enumerate_monitors() -> Result<Vec<MonitorInfo>, String> {
    Err("截图功能仅支持 Windows".to_string())
}

#[cfg(windows)]
fn enumerate_windows() -> Vec<WindowRect> {
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, RECT};
    use windows_sys::Win32::Graphics::Dwm::{
        DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetWindowLongW, GetWindowRect, GetWindowTextW, IsIconic,
        IsWindowVisible, GWL_EXSTYLE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
    };

    const SKIP_CLASSES: &[&str] = &[
        "Progman",
        "WorkerW",
        "Shell_TrayWnd",
        "Shell_SecondaryTrayWnd",
        "Windows.UI.Core.CoreWindow",
    ];
    // Kira 自己的截图辅助窗口（浮层 / 贴图 / 录制条）标题：它们已被排除出捕获，不参与吸附。
    // 不能按进程号整体排除其它 Kira 窗口，否则主窗口不在吸附列表里，悬停会错选到后面的窗口。
    const SKIP_TITLES: &[&str] = &[
        "Kira Screenshot",
        "Kira Pin",
        "Kira Pin Edit",
        "Kira Recording",
    ];

    unsafe extern "system" fn callback(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let out = &mut *(lparam as *mut Vec<WindowRect>);
        if IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
            return 1;
        }
        let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        if (ex_style & (WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT)) != 0 {
            return 1;
        }
        let mut cloaked: u32 = 0;
        if DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED as u32,
            &mut cloaked as *mut _ as *mut _,
            std::mem::size_of::<u32>() as u32,
        ) == 0
            && cloaked != 0
        {
            return 1;
        }
        let mut title_buf = [0u16; 256];
        let tlen = GetWindowTextW(hwnd, title_buf.as_mut_ptr(), title_buf.len() as i32);
        if tlen <= 0 {
            return 1;
        }
        let title = String::from_utf16_lossy(&title_buf[..tlen as usize]);
        if SKIP_TITLES.contains(&title.as_str()) {
            return 1;
        }
        let mut class_buf = [0u16; 128];
        let clen = GetClassNameW(hwnd, class_buf.as_mut_ptr(), class_buf.len() as i32);
        let class = String::from_utf16_lossy(&class_buf[..clen.max(0) as usize]);
        if SKIP_CLASSES.contains(&class.as_str()) {
            return 1;
        }
        let mut rect: RECT = std::mem::zeroed();
        let hr = DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS as u32,
            &mut rect as *mut _ as *mut _,
            std::mem::size_of::<RECT>() as u32,
        );
        if hr != 0 && GetWindowRect(hwnd, &mut rect) == 0 {
            return 1;
        }
        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;
        if width <= 0 || height <= 0 {
            return 1;
        }
        out.push(WindowRect {
            title,
            x: rect.left,
            y: rect.top,
            width,
            height,
        });
        1
    }

    let mut out = Vec::new();
    unsafe {
        EnumWindows(Some(callback), &mut out as *mut _ as LPARAM);
    }
    out
}

#[cfg(not(windows))]
fn enumerate_windows() -> Vec<WindowRect> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bgra_to_rgba_swaps_red_blue_and_sets_alpha() {
        let mut px = vec![10u8, 20, 30, 0, 1, 2, 3, 77];
        bgra_to_rgba(&mut px);
        assert_eq!(px, vec![30, 20, 10, 255, 3, 2, 1, 255]);
    }

    #[test]
    fn encode_png_rejects_mismatched_pixel_length() {
        let err = encode_png(vec![0; 4], 2, 2).unwrap_err();
        assert!(err.contains("像素"));
    }

    #[test]
    fn encode_png_produces_valid_png_signature() {
        let png = encode_png(vec![255; 4 * 4 * 4], 4, 4).unwrap();
        assert!(png.starts_with(&[0x89, b'P', b'N', b'G']));
    }

    #[test]
    fn encode_png_fast_rejects_mismatched_pixel_length() {
        let err = encode_png_fast(vec![0; 4], 2, 2).unwrap_err();
        assert!(err.contains("像素"));
    }

    #[test]
    fn encode_png_fast_round_trips_pixels() {
        let mut pixels = vec![0u8; 3 * 2 * 4];
        for (i, px) in pixels.chunks_exact_mut(4).enumerate() {
            px[0] = (i * 7) as u8;
            px[1] = (i * 13) as u8;
            px[2] = (i * 29) as u8;
            px[3] = 255;
        }
        let png = encode_png_fast(pixels.clone(), 3, 2).unwrap();
        assert!(png.starts_with(&[0x89, b'P', b'N', b'G']));
        let decoded = image::load_from_memory_with_format(&png, image::ImageFormat::Png)
            .unwrap()
            .to_rgba8();
        assert_eq!(decoded.into_raw(), pixels);
    }
}
