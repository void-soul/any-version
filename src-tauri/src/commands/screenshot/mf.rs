//! Media Foundation H.264 MP4 编码（SinkWriter + NV12 输入）。
//!
//! 录屏帧缓冲为 RGBA，编码前在 CPU 侧转换为 NV12（BT.601 有限范围），
//! 再由系统 H.264 编码器 MFT 输出 MP4 文件。
#![cfg(windows)]

use std::path::Path;

use windows::core::HSTRING;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

fn mf_err(e: windows::core::Error, what: &str) -> String {
    format!("{what}: {e}")
}

fn bitrate_for(width: u32, height: u32, fps: u32) -> u32 {
    let pixels_per_sec = (width as f64) * (height as f64) * (fps as f64);
    // 约 0.22 bit/pixel，限制在 1.5~8 Mbps，兼顾清晰度与文件体积
    (pixels_per_sec * 0.22).clamp(1_500_000.0, 8_000_000.0) as u32
}

fn pack_ratio(n: u32, d: u32) -> u64 {
    ((n as u64) << 32) | d as u64
}

fn clamp_u8(v: i32) -> u8 {
    v.clamp(0, 255) as u8
}

/// RGBA → NV12（偶数宽高，BT.601 有限范围；Y 平面 + 交错 UV 平面）。
pub fn rgba_to_nv12(rgba: &[u8], width: usize, height: usize, out: &mut Vec<u8>) {
    let y_size = width * height;
    out.clear();
    out.resize(y_size + y_size / 2, 0);
    for row in 0..height {
        for col in 0..width {
            let idx = (row * width + col) * 4;
            let (r, g, b) = (rgba[idx] as i32, rgba[idx + 1] as i32, rgba[idx + 2] as i32);
            let y = ((66 * r + 129 * g + 25 * b + 128) >> 8) + 16;
            out[row * width + col] = clamp_u8(y);
        }
    }
    let uv_base = y_size;
    let chroma_w = width / 2;
    let chroma_h = height / 2;
    for cy in 0..chroma_h {
        for cx in 0..chroma_w {
            let mut sum_u = 0i32;
            let mut sum_v = 0i32;
            for dy in 0..2 {
                for dx in 0..2 {
                    let row = cy * 2 + dy;
                    let col = cx * 2 + dx;
                    let idx = (row * width + col) * 4;
                    let (r, g, b) = (rgba[idx] as i32, rgba[idx + 1] as i32, rgba[idx + 2] as i32);
                    sum_u += ((-38 * r - 74 * g + 112 * b + 128) >> 8) + 128;
                    sum_v += ((112 * r - 94 * g - 18 * b + 128) >> 8) + 128;
                }
            }
            let uv_idx = uv_base + (cy * chroma_w + cx) * 2;
            out[uv_idx] = clamp_u8((sum_u + 2) / 4);
            out[uv_idx + 1] = clamp_u8((sum_v + 2) / 4);
        }
    }
}

/// 把 RGBA 帧序列编码为 H.264 MP4 文件。宽高必须为偶数且与帧数据一致。
pub fn encode_mp4(
    path: &Path,
    frames: &[Vec<u8>],
    width: u32,
    height: u32,
    fps: u32,
) -> Result<(), String> {
    let mut next_frame = |index: usize| {
        frames
            .get(index)
            .cloned()
            .ok_or_else(|| "录像帧序号越界".to_string())
    };
    let mut on_frame = |_done: usize, _total: usize| {};
    encode_mp4_each(
        path,
        frames.len(),
        width,
        height,
        fps,
        &mut next_frame,
        &mut on_frame,
    )
}

/// 逐帧取 RGBA 数据编码为 H.264 MP4；每写完一帧回调 `on_frame(已完成帧数, 总帧数)`。
pub fn encode_mp4_each(
    path: &Path,
    frame_count: usize,
    width: u32,
    height: u32,
    fps: u32,
    next_frame: &mut dyn FnMut(usize) -> Result<Vec<u8>, String>,
    on_frame: &mut dyn FnMut(usize, usize),
) -> Result<(), String> {
    if frame_count == 0 {
        return Err("没有可编码的录制帧".to_string());
    }
    let w = width as usize;
    let h = height as usize;
    if w < 2 || h < 2 || w % 2 != 0 || h % 2 != 0 {
        return Err("MP4 录制尺寸必须为不小于 2 的偶数".to_string());
    }
    let fps = fps.max(1);
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        MFStartup(MF_VERSION, MFSTARTUP_FULL)
            .map_err(|e| mf_err(e, "初始化 Media Foundation 失败"))?;
        let result = encode_inner(path, frame_count, width, height, fps, next_frame, on_frame);
        let _ = MFShutdown();
        result
    }
}

unsafe fn encode_inner(
    path: &Path,
    frame_count: usize,
    width: u32,
    height: u32,
    fps: u32,
    next_frame: &mut dyn FnMut(usize) -> Result<Vec<u8>, String>,
    on_frame: &mut dyn FnMut(usize, usize),
) -> Result<(), String> {
    let mut attrs: Option<IMFAttributes> = None;
    MFCreateAttributes(&mut attrs, 1).map_err(|e| mf_err(e, "创建编码器属性失败"))?;
    let attrs = attrs.ok_or_else(|| "创建编码器属性失败: 空属性".to_string())?;
    attrs
        .SetUINT32(&MF_SINK_WRITER_DISABLE_THROTTLING, 1)
        .map_err(|e| mf_err(e, "设置编码器属性失败"))?;
    let url = HSTRING::from(path.as_os_str());
    let writer = MFCreateSinkWriterFromURL(&url, None::<&IMFByteStream>, &attrs)
        .map_err(|e| mf_err(e, "创建 MP4 编码器失败"))?;

    let out_type = MFCreateMediaType().map_err(|e| mf_err(e, "创建输出媒体类型失败"))?;
    out_type
        .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
        .map_err(|e| mf_err(e, "设置输出主类型失败"))?;
    out_type
        .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)
        .map_err(|e| mf_err(e, "设置 H264 输出失败"))?;
    out_type
        .SetUINT32(&MF_MT_AVG_BITRATE, bitrate_for(width, height, fps))
        .map_err(|e| mf_err(e, "设置码率失败"))?;
    out_type
        .SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)
        .map_err(|e| mf_err(e, "设置输出扫描方式失败"))?;
    out_type
        .SetUINT64(&MF_MT_FRAME_SIZE, pack_ratio(width, height))
        .map_err(|e| mf_err(e, "设置输出尺寸失败"))?;
    out_type
        .SetUINT64(&MF_MT_FRAME_RATE, pack_ratio(fps, 1))
        .map_err(|e| mf_err(e, "设置输出帧率失败"))?;
    out_type
        .SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack_ratio(1, 1))
        .map_err(|e| mf_err(e, "设置像素宽高比失败"))?;
    out_type
        .SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_Main.0 as u32)
        .map_err(|e| mf_err(e, "设置 H264 Profile 失败"))?;
    let stream = writer
        .AddStream(&out_type)
        .map_err(|e| mf_err(e, "添加视频流失败"))?;

    let in_type = MFCreateMediaType().map_err(|e| mf_err(e, "创建输入媒体类型失败"))?;
    in_type
        .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
        .map_err(|e| mf_err(e, "设置输入主类型失败"))?;
    in_type
        .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)
        .map_err(|e| mf_err(e, "设置 NV12 输入失败"))?;
    in_type
        .SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)
        .map_err(|e| mf_err(e, "设置输入扫描方式失败"))?;
    in_type
        .SetUINT64(&MF_MT_FRAME_SIZE, pack_ratio(width, height))
        .map_err(|e| mf_err(e, "设置输入尺寸失败"))?;
    in_type
        .SetUINT64(&MF_MT_FRAME_RATE, pack_ratio(fps, 1))
        .map_err(|e| mf_err(e, "设置输入帧率失败"))?;
    in_type
        .SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack_ratio(1, 1))
        .map_err(|e| mf_err(e, "设置输入像素宽高比失败"))?;
    in_type
        .SetUINT32(&MF_MT_DEFAULT_STRIDE, width)
        .map_err(|e| mf_err(e, "设置输入步长失败"))?;
    writer
        .SetInputMediaType(stream, &in_type, None::<&IMFAttributes>)
        .map_err(|e| mf_err(e, "设置编码器输入类型失败"))?;
    writer
        .BeginWriting()
        .map_err(|e| mf_err(e, "启动编码写入失败"))?;

    let frame_duration = (10_000_000i64 / fps as i64).max(1);
    let expected = width as usize * height as usize * 4;
    let mut nv12: Vec<u8> = Vec::new();
    for index in 0..frame_count {
        let frame = next_frame(index)?;
        if frame.len() != expected {
            return Err(format!("第 {} 帧尺寸与录制尺寸不匹配", index + 1));
        }
        rgba_to_nv12(&frame, width as usize, height as usize, &mut nv12);
        let buffer =
            MFCreateMemoryBuffer(nv12.len() as u32).map_err(|e| mf_err(e, "创建编码缓冲失败"))?;
        let mut ptr: *mut u8 = std::ptr::null_mut();
        buffer
            .Lock(&mut ptr, None, None)
            .map_err(|e| mf_err(e, "锁定编码缓冲失败"))?;
        if ptr.is_null() {
            return Err("锁定编码缓冲失败: 空指针".to_string());
        }
        std::ptr::copy_nonoverlapping(nv12.as_ptr(), ptr, nv12.len());
        let unlock = buffer.Unlock();
        unlock.map_err(|e| mf_err(e, "解锁编码缓冲失败"))?;
        buffer
            .SetCurrentLength(nv12.len() as u32)
            .map_err(|e| mf_err(e, "设置编码缓冲长度失败"))?;
        let sample = MFCreateSample().map_err(|e| mf_err(e, "创建编码样本失败"))?;
        sample
            .AddBuffer(&buffer)
            .map_err(|e| mf_err(e, "添加编码缓冲失败"))?;
        sample
            .SetSampleTime(index as i64 * frame_duration)
            .map_err(|e| mf_err(e, "设置帧时间戳失败"))?;
        sample
            .SetSampleDuration(frame_duration)
            .map_err(|e| mf_err(e, "设置帧时长失败"))?;
        writer
            .WriteSample(stream, &sample)
            .map_err(|e| mf_err(e, "写入编码帧失败"))?;
        on_frame(index + 1, frame_count);
    }
    writer
        .Finalize()
        .map_err(|e| mf_err(e, "完成 MP4 写入失败"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgba_to_nv12_converts_black_white_and_red() {
        // 2x2 纯红：Y 约 81，U/V 约 90/240（BT.601 有限范围）
        let red = vec![255u8, 0, 0, 255].repeat(4);
        let mut nv12 = Vec::new();
        rgba_to_nv12(&red, 2, 2, &mut nv12);
        assert_eq!(nv12.len(), 6);
        assert!((nv12[0] as i32 - 81).abs() <= 2);
        assert!((nv12[4] as i32 - 90).abs() <= 2);
        assert!((nv12[5] as i32 - 240).abs() <= 2);
        let black = vec![0u8, 0, 0, 255].repeat(4);
        rgba_to_nv12(&black, 2, 2, &mut nv12);
        assert_eq!(nv12[0], 16);
        assert_eq!(nv12[4], 128);
        assert_eq!(nv12[5], 128);
        let white = vec![255u8, 255, 255, 255].repeat(4);
        rgba_to_nv12(&white, 2, 2, &mut nv12);
        assert_eq!(nv12[0], 235);
    }

    #[test]
    fn bitrate_scales_with_resolution_and_fps() {
        let small = bitrate_for(320, 240, 10);
        let large = bitrate_for(1920, 1080, 30);
        assert_eq!(small, 1_500_000);
        assert!(large > small && large <= 8_000_000);
    }
}
