//! 录屏点击特效：后台线程轮询鼠标按键按下边沿，把扩散淡出的圆环画进录制帧。
#![cfg(windows)]

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// 单次点击涟漪持续时长（毫秒）。
const PULSE_MS: f32 = 420.0;
/// 按键轮询间隔，尽量避免漏掉短促点击。
const POLL_MS: u64 = 5;
const RING_COLOR: [u8; 3] = [255, 255, 255];

#[derive(Clone, Copy)]
struct ClickEvent {
    x: i32,
    y: i32,
    at: Instant,
}

/// 点击特效叠加器：`Drop` 时停止轮询线程。
pub struct ClickOverlay {
    events: Arc<Mutex<Vec<ClickEvent>>>,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl ClickOverlay {
    pub fn start() -> Self {
        let events = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let thread_events = Arc::clone(&events);
        let thread_stop = Arc::clone(&stop);
        let handle = thread::spawn(move || poll_clicks(thread_events, thread_stop));
        Self {
            events,
            stop,
            handle: Some(handle),
        }
    }

    /// 把仍在扩散中的点击涟漪画到输出帧（RGBA）。
    /// `region` 为录制区域在屏幕物理坐标中的 `(x, y, w, h)`，`frame` 为 `out_w × out_h`。
    pub fn paint(&self, frame: &mut [u8], out_w: u32, out_h: u32, region: (i32, i32, u32, u32)) {
        let (rx, ry, rw, rh) = region;
        if rw == 0
            || rh == 0
            || out_w == 0
            || out_h == 0
            || frame.len() < (out_w as usize) * (out_h as usize) * 4
        {
            return;
        }
        let now = Instant::now();
        let active: Vec<ClickEvent> = {
            let mut guard = self.events.lock().unwrap_or_else(|e| e.into_inner());
            guard.retain(|event| now.duration_since(event.at).as_secs_f32() * 1000.0 < PULSE_MS);
            guard.clone()
        };
        if active.is_empty() {
            return;
        }
        let fx = out_w as f32 / rw as f32;
        let fy = out_h as f32 / rh as f32;
        let unit = fx.min(fy).max(0.5);
        for event in active {
            let age_ms = now.duration_since(event.at).as_secs_f32() * 1000.0;
            let t = (age_ms / PULSE_MS).clamp(0.0, 1.0);
            let cx = (event.x - rx) as f32 * fx;
            let cy = (event.y - ry) as f32 * fy;
            if cx < 0.0 || cy < 0.0 || cx >= out_w as f32 || cy >= out_h as f32 {
                continue;
            }
            draw_ring(
                frame,
                out_w,
                out_h,
                cx,
                cy,
                (9.0 + 20.0 * t) * unit,
                (2.5 * unit).max(1.4),
                (1.0 - t) * 0.85,
            );
        }
    }
}

impl Drop for ClickOverlay {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn draw_ring(
    frame: &mut [u8],
    w: u32,
    h: u32,
    cx: f32,
    cy: f32,
    radius: f32,
    thickness: f32,
    alpha: f32,
) {
    if w == 0 || h == 0 || frame.len() < (w as usize) * (h as usize) * 4 {
        return;
    }
    let outer = radius + thickness * 0.5;
    if cx + outer < 0.0 || cy + outer < 0.0 || cx - outer >= w as f32 || cy - outer >= h as f32 {
        return;
    }
    let x0 = (cx - outer).floor().clamp(0.0, (w - 1) as f32) as u32;
    let x1 = (cx + outer).ceil().clamp(0.0, (w - 1) as f32) as u32;
    let y0 = (cy - outer).floor().clamp(0.0, (h - 1) as f32) as u32;
    let y1 = (cy + outer).ceil().clamp(0.0, (h - 1) as f32) as u32;
    for y in y0..=y1 {
        for x in x0..=x1 {
            let dx = x as f32 + 0.5 - cx;
            let dy = y as f32 + 0.5 - cy;
            let dist = (dx * dx + dy * dy).sqrt();
            let band = (thickness * 0.5 - (dist - radius).abs()).clamp(0.0, 1.0);
            if band <= 0.0 {
                continue;
            }
            let a = (alpha * band).clamp(0.0, 1.0);
            let index = ((y as usize * w as usize) + x as usize) * 4;
            for channel in 0..3 {
                let base = frame[index + channel] as f32;
                frame[index + channel] =
                    (base * (1.0 - a) + RING_COLOR[channel] as f32 * a).round() as u8;
            }
            frame[index + 3] = 255;
        }
    }
}

#[cfg(windows)]
fn poll_clicks(events: Arc<Mutex<Vec<ClickEvent>>>, stop: Arc<AtomicBool>) {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON,
    };
    use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
    let keys = [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON];
    let mut prev = [false; 3];
    while !stop.load(Ordering::SeqCst) {
        let mut clicked = false;
        for (index, key) in keys.iter().enumerate() {
            let down = (unsafe { GetAsyncKeyState(key.0 as i32) } as u16 & 0x8000) != 0;
            if down && !prev[index] {
                clicked = true;
            }
            prev[index] = down;
        }
        if clicked {
            let mut point = POINT::default();
            if unsafe { GetCursorPos(&mut point) }.is_ok() {
                events
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(ClickEvent {
                        x: point.x,
                        y: point.y,
                        at: Instant::now(),
                    });
            }
        }
        thread::sleep(Duration::from_millis(POLL_MS));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blank_frame(w: u32, h: u32) -> Vec<u8> {
        let mut frame = vec![0u8; (w * h * 4) as usize];
        for pixel in frame.chunks_exact_mut(4) {
            pixel[3] = 255;
        }
        frame
    }

    #[test]
    fn draw_ring_paints_ring_pixels_only() {
        let mut frame = blank_frame(64, 64);
        draw_ring(&mut frame, 64, 64, 32.0, 32.0, 20.0, 3.0, 1.0);
        // 圆环经过 (32, 12) 附近：被点亮。
        let on_ring = ((12 * 64 + 32) * 4) as usize;
        assert_eq!(frame[on_ring], 255);
        // 圆心内部与远处保持黑色。
        let center = ((32 * 64 + 32) * 4) as usize;
        assert_eq!(frame[center], 0);
        let far = ((2 * 64 + 2) * 4) as usize;
        assert_eq!(frame[far], 0);
    }

    #[test]
    fn draw_ring_handles_partial_out_of_bounds() {
        let mut frame = blank_frame(32, 32);
        // 圆心在左上角附近，不 panic 且至少点亮环上可见像素。
        draw_ring(&mut frame, 32, 32, -4.0, -4.0, 12.0, 2.0, 1.0);
        let changed = frame
            .chunks_exact(4)
            .filter(|pixel| pixel[0] > 0 || pixel[1] > 0 || pixel[2] > 0)
            .count();
        assert!(changed > 0);
    }

    #[test]
    fn paint_maps_screen_click_to_output_coords() {
        let overlay = ClickOverlay {
            events: Arc::new(Mutex::new(vec![ClickEvent {
                x: 1100,
                y: 600,
                at: Instant::now(),
            }])),
            stop: Arc::new(AtomicBool::new(true)),
            handle: None,
        };
        let mut frame = blank_frame(200, 100);
        // 录制区域位于屏幕 (100, 100)，960x480 输出映射到 200x100 -> 点击点落在 (200, 100)。
        // 用区域 (100, 100, 1000, 500) 让点击点落在输出 (200, 100) 以外则不绘制。
        overlay.paint(&mut frame, 200, 100, (100, 100, 2000, 1000));
        // 点击 (1100, 600) 映射到 (100, 50)，靠近圆心处无环（环半径 9），换用偏一点的位置验证有绘制。
        let overlay2 = ClickOverlay {
            events: Arc::new(Mutex::new(vec![ClickEvent {
                x: 1100,
                y: 600,
                at: Instant::now(),
            }])),
            stop: Arc::new(AtomicBool::new(true)),
            handle: None,
        };
        let mut frame2 = blank_frame(200, 100);
        overlay2.paint(&mut frame2, 200, 100, (1000, 500, 200, 200));
        let changed = frame2
            .chunks_exact(4)
            .filter(|pixel| pixel[0] > 0 || pixel[1] > 0 || pixel[2] > 0)
            .count();
        assert!(changed > 0);
    }

    #[test]
    fn expired_events_are_dropped() {
        let overlay = ClickOverlay {
            events: Arc::new(Mutex::new(vec![ClickEvent {
                x: 50,
                y: 50,
                at: Instant::now() - Duration::from_millis(1000),
            }])),
            stop: Arc::new(AtomicBool::new(true)),
            handle: None,
        };
        let mut frame = blank_frame(120, 120);
        overlay.paint(&mut frame, 120, 120, (0, 0, 120, 120));
        assert!(frame
            .chunks_exact(4)
            .all(|pixel| pixel[0] == 0 && pixel[1] == 0 && pixel[2] == 0));
    }
}
