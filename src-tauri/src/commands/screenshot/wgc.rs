//! Windows Graphics Capture（WGC）抓屏实现。
//!
//! 通过 D3D11 + `Direct3D11CaptureFramePool::CreateFreeThreaded` 抓取显示器画面，
//! 可捕获硬件叠加层/受保护视频内容，并支持直接裁剪到指定区域；
//! 供冻结截图、长截图滚动抓帧与区域录屏复用。
#![cfg(windows)]

use std::sync::Mutex;
use std::time::{Duration, Instant};

use windows::core::Interface;
use windows::Graphics::Capture::{
    Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Win32::Foundation::{HMODULE, POINT};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL, D3D_FEATURE_LEVEL_11_0,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D, D3D11_BOX,
    D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAPPED_SUBRESOURCE,
    D3D11_MAP_READ, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTONEAREST};
use windows::Win32::System::WinRT::Direct3D11::{
    CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};

use super::capture::{bgra_to_rgba, MonitorInfo};

struct Device {
    d3d: ID3D11Device,
    ctx: ID3D11DeviceContext,
    rt: IDirect3DDevice,
}

/// 全局复用的 D3D11 设备：`D3D11CreateDevice` 单次耗时约 170–200ms，
/// 截图/长截图/录制共用同一设备可显著缩短启动耗时。设备丢失时清空缓存。
static SHARED_D3D: Mutex<Option<(ID3D11Device, ID3D11DeviceContext)>> = Mutex::new(None);

fn create_device() -> Result<Device, String> {
    // WinRT 初始化按线程生效：复用缓存的 D3D 设备时也要确保当前线程已初始化 MTA。
    let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
    let (d3d, ctx) = shared_d3d_device()?;
    unsafe {
        let dxgi: IDXGIDevice = d3d.cast().map_err(|e| format!("获取 DXGI 设备失败: {e}"))?;
        let inspectable = CreateDirect3D11DeviceFromDXGIDevice(&dxgi)
            .map_err(|e| format!("创建 WinRT 图形设备失败: {e}"))?;
        let rt: IDirect3DDevice = inspectable
            .cast()
            .map_err(|e| format!("转换 WinRT 图形设备失败: {e}"))?;
        Ok(Device { d3d, ctx, rt })
    }
}

fn shared_d3d_device() -> Result<(ID3D11Device, ID3D11DeviceContext), String> {
    let mut guard = SHARED_D3D.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((d3d, ctx)) = guard.as_ref() {
        return Ok((d3d.clone(), ctx.clone()));
    }
    let (d3d, ctx) = create_raw_device()?;
    *guard = Some((d3d.clone(), ctx.clone()));
    Ok((d3d, ctx))
}

fn create_raw_device() -> Result<(ID3D11Device, ID3D11DeviceContext), String> {
    unsafe {
        let mut d3d: Option<ID3D11Device> = None;
        let mut ctx: Option<ID3D11DeviceContext> = None;
        let mut level = D3D_FEATURE_LEVEL(0);
        let levels = [D3D_FEATURE_LEVEL_11_0];
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(&levels),
            D3D11_SDK_VERSION,
            Some(&mut d3d),
            Some(&mut level),
            Some(&mut ctx),
        )
        .map_err(|e| format!("创建 D3D11 设备失败: {e}"))?;
        let d3d = d3d.ok_or_else(|| "创建 D3D11 设备失败: 空设备".to_string())?;
        let ctx = ctx.ok_or_else(|| "创建 D3D11 设备失败: 空上下文".to_string())?;
        Ok((d3d, ctx))
    }
}

fn invalidate_shared_device() {
    *SHARED_D3D.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// 一个显示器的 WGC 捕获会话；持续接收帧，可反复抓取。
pub struct WgcCapture {
    device: Device,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    width: u32,
    height: u32,
}

impl WgcCapture {
    /// 按显示器左上角物理坐标（`MonitorInfo.x/y`）定位显示器并开始捕获。
    /// `cursor` 为 true 时把系统鼠标指针一并画进捕获帧（录屏用；截图/长截图传 false）。
    pub fn start_monitor(x: i32, y: i32, cursor: bool) -> Result<Self, String> {
        if let Ok(false) = GraphicsCaptureSession::IsSupported() {
            return Err("当前系统不支持 Windows Graphics Capture".to_string());
        }
        let device = create_device()?;
        let hmon = unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST) };
        let interop: IGraphicsCaptureItemInterop =
            windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()
                .map_err(|e| format!("获取 WGC 工厂失败: {e}"))?;
        let item: GraphicsCaptureItem = unsafe { interop.CreateForMonitor(hmon) }
            .map_err(|e| format!("创建显示器捕获项失败: {e}"))?;
        let size = item.Size().map_err(|e| format!("读取捕获尺寸失败: {e}"))?;
        if size.Width <= 0 || size.Height <= 0 {
            return Err("捕获尺寸无效".to_string());
        }
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &device.rt,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            2,
            size,
        )
        .map_err(|e| {
            invalidate_shared_device();
            format!("创建帧池失败: {e}")
        })?;
        let session = pool.CreateCaptureSession(&item).map_err(|e| {
            invalidate_shared_device();
            format!("创建捕获会话失败: {e}")
        })?;
        let _ = session.SetIsCursorCaptureEnabled(cursor);
        let _ = session.SetIsBorderRequired(false);
        session.StartCapture().map_err(|e| {
            invalidate_shared_device();
            format!("启动捕获失败: {e}")
        })?;
        Ok(Self {
            device,
            pool,
            session,
            width: size.Width as u32,
            height: size.Height as u32,
        })
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    /// 等待下一帧（最多 `timeout_ms`），可只复制画面中的 `region = (x, y, w, h)` 区域。
    /// 返回 RGBA（alpha 固定 255）。
    pub fn grab_frame(
        &self,
        timeout_ms: u64,
        region: Option<(u32, u32, u32, u32)>,
    ) -> Result<Vec<u8>, String> {
        let deadline = Instant::now() + Duration::from_millis(timeout_ms);
        loop {
            match self.pool.TryGetNextFrame() {
                Ok(frame) => {
                    let res = self.copy_frame(&frame, region);
                    let _ = frame.Close();
                    return res;
                }
                Err(err) => {
                    if Instant::now() >= deadline {
                        return Err(format!("等待抓屏帧超时: {}", err.message()));
                    }
                    std::thread::sleep(Duration::from_millis(8));
                }
            }
        }
    }

    fn copy_frame(
        &self,
        frame: &Direct3D11CaptureFrame,
        region: Option<(u32, u32, u32, u32)>,
    ) -> Result<Vec<u8>, String> {
        let surface = frame
            .Surface()
            .map_err(|e| format!("读取帧表面失败: {e}"))?;
        let access: IDirect3DDxgiInterfaceAccess =
            surface.cast().map_err(|e| format!("获取帧接口失败: {e}"))?;
        let texture: ID3D11Texture2D =
            unsafe { access.GetInterface() }.map_err(|e| format!("获取帧纹理失败: {e}"))?;
        let mut src_desc = D3D11_TEXTURE2D_DESC::default();
        unsafe { texture.GetDesc(&mut src_desc) };
        let (src_w, src_h) = (src_desc.Width, src_desc.Height);
        let (rx, ry, rw, rh) = match region {
            Some((x, y, w, h)) => {
                let out = x.checked_add(w).map_or(true, |r| r > src_w || w == 0)
                    || y.checked_add(h).map_or(true, |b| b > src_h || h == 0);
                if out {
                    return Err("抓屏区域超出画面范围".to_string());
                }
                (x, y, w, h)
            }
            None => (0, 0, src_w, src_h),
        };
        let desc = D3D11_TEXTURE2D_DESC {
            Width: rw,
            Height: rh,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            MiscFlags: 0,
        };
        let mut staging: Option<ID3D11Texture2D> = None;
        if let Err(e) = unsafe {
            self.device
                .d3d
                .CreateTexture2D(&desc, None, Some(&mut staging))
        } {
            invalidate_shared_device();
            return Err(format!("创建回读纹理失败: {e}"));
        }
        let staging = staging.ok_or_else(|| "创建回读纹理失败: 空纹理".to_string())?;
        unsafe {
            if region.is_some() {
                let src_box = D3D11_BOX {
                    left: rx,
                    top: ry,
                    front: 0,
                    right: rx + rw,
                    bottom: ry + rh,
                    back: 1,
                };
                self.device.ctx.CopySubresourceRegion(
                    &staging,
                    0,
                    0,
                    0,
                    0,
                    &texture,
                    0,
                    Some(&src_box),
                );
            } else {
                self.device.ctx.CopyResource(&staging, &texture);
            }
        }
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        if let Err(e) = unsafe {
            self.device
                .ctx
                .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
        } {
            invalidate_shared_device();
            return Err(format!("映射回读纹理失败: {e}"));
        }
        let row_bytes = (rw as usize) * 4;
        let mut rgba = vec![0u8; row_bytes * rh as usize];
        unsafe {
            let base = mapped.pData as *const u8;
            let pitch = mapped.RowPitch as usize;
            for row in 0..rh as usize {
                let src = std::slice::from_raw_parts(base.add(row * pitch), row_bytes);
                let dst = &mut rgba[row * row_bytes..(row + 1) * row_bytes];
                dst.copy_from_slice(src);
            }
            self.device.ctx.Unmap(&staging, 0);
        }
        bgra_to_rgba(&mut rgba);
        Ok(rgba)
    }
}

impl Drop for WgcCapture {
    fn drop(&mut self) {
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}

/// 用 WGC 抓取整个显示器（RGBA，尺寸与 `MonitorInfo` 一致）。
pub fn capture_monitor(monitor: &MonitorInfo) -> Result<Vec<u8>, String> {
    let started = Instant::now();
    let cap = WgcCapture::start_monitor(monitor.x, monitor.y, false)?;
    let start_ms = started.elapsed().as_millis();
    let grabbed = cap.grab_frame(1200, None);
    let total_ms = started.elapsed().as_millis();
    crate::exit_log::exit_log(&format!(
        "[截图] WGC monitor={} 启动={}ms 等帧={}ms 小计={}ms",
        monitor.index,
        start_ms,
        total_ms.saturating_sub(start_ms),
        total_ms
    ));
    let rgba = grabbed?;
    let expected = (monitor.width as usize) * (monitor.height as usize) * 4;
    if rgba.len() != expected {
        return Err(format!(
            "WGC 画面尺寸不匹配: {}x{} / 期望 {}x{}",
            cap.width(),
            cap.height(),
            monitor.width,
            monitor.height
        ));
    }
    Ok(rgba)
}
