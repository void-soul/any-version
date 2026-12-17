//! 录屏编码与帧合成辅助：最近邻缩放、GIF/MP4 逐帧编码、马赛克与标注层叠加。
use std::path::{Path, PathBuf};

use super::record_export::VideoMosaic;

/// 最近邻缩放 RGBA 图像。
pub(super) fn scale_rgba_nearest(src: &[u8], sw: u32, sh: u32, dw: u32, dh: u32) -> Vec<u8> {
    if sw == dw && sh == dh {
        return src.to_vec();
    }
    let mut out = vec![0u8; dw as usize * dh as usize * 4];
    let sw = sw as usize;
    let sh = sh as usize;
    for y in 0..dh as usize {
        let sy = (y * sh / dh as usize).min(sh.saturating_sub(1));
        let src_row = sy * sw * 4;
        let dst_row = y * dw as usize * 4;
        for x in 0..dw as usize {
            let sx = (x * sw / dw as usize).min(sw.saturating_sub(1));
            let s = src_row + sx * 4;
            let d = dst_row + x * 4;
            out[d..d + 4].copy_from_slice(&src[s..s + 4]);
        }
    }
    out
}

/// 在目录内生成不重名的媒体文件路径：`<stem>.<ext>` 已存在则追加 `_2`、`_3`…
pub(super) fn unique_media_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let first = dir.join(format!("{stem}.{ext}"));
    if !first.exists() {
        return first;
    }
    let mut n = 2u32;
    loop {
        let candidate = dir.join(format!("{stem}_{n}.{ext}"));
        if !candidate.exists() {
            return candidate;
        }
        n = n.saturating_add(1);
    }
}

/// 保存覆盖前使用的同目录临时文件名（保留原扩展名以匹配编码容器）。
pub(super) fn temp_annotated_path(source: &Path) -> PathBuf {
    let parent = source.parent().map(Path::to_path_buf).unwrap_or_default();
    let stem = source
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "Recording".to_string());
    let ext = source
        .extension()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "mp4".to_string());
    parent.join(format!("{stem}.annotated.{ext}"))
}

fn encode_gif_each(
    path: &Path,
    frame_count: usize,
    width: u32,
    height: u32,
    fps: u32,
    next_frame: &mut dyn FnMut(usize) -> Result<Vec<u8>, String>,
    on_frame: &mut dyn FnMut(usize, usize),
) -> Result<(), String> {
    use image::codecs::gif::{GifEncoder, Repeat};
    use image::{Delay, Frame, RgbaImage};
    let file = std::fs::File::create(path).map_err(|e| format!("创建 GIF 文件失败: {e}"))?;
    let writer = std::io::BufWriter::new(file);
    let mut encoder = GifEncoder::new_with_speed(writer, 10);
    encoder
        .set_repeat(Repeat::Infinite)
        .map_err(|e| format!("设置 GIF 循环失败: {e}"))?;
    let delay = Delay::from_numer_denom_ms(1000, fps.max(1));
    for index in 0..frame_count {
        let rgba = next_frame(index)?;
        let img = RgbaImage::from_raw(width, height, rgba)
            .ok_or_else(|| format!("第 {} 帧尺寸不匹配", index + 1))?;
        let frame = Frame::from_parts(img, 0, 0, delay);
        encoder
            .encode_frame(frame)
            .map_err(|e| format!("GIF 编码失败: {e}"))?;
        on_frame(index + 1, frame_count);
    }
    Ok(())
}

/// 逐帧编码为 MP4 或 GIF；`on_frame(已完成帧数, 总帧数)` 每写完一帧回调一次。
pub(super) fn encode_media(
    path: &Path,
    format: &str,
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
    if format == "gif" {
        encode_gif_each(path, frame_count, width, height, fps, next_frame, on_frame)
    } else {
        super::mf::encode_mp4_each(path, frame_count, width, height, fps, next_frame, on_frame)
    }
}

/// 对帧内指定矩形做马赛克（按 block 网格求平均色填充）。
pub(super) fn pixelate_rgba(frame: &mut [u8], fw: u32, fh: u32, rect: &VideoMosaic) {
    let x0 = rect.x.min(fw);
    let y0 = rect.y.min(fh);
    let x1 = rect.x.saturating_add(rect.width).min(fw);
    let y1 = rect.y.saturating_add(rect.height).min(fh);
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let block = rect.block.max(2);
    let row_len = fw as usize * 4;
    let mut cy = y0;
    while cy < y1 {
        let ch = block.min(y1 - cy);
        let mut cx = x0;
        while cx < x1 {
            let cw = block.min(x1 - cx);
            let mut sum = [0u64; 4];
            let mut count = 0u64;
            for y in cy..cy + ch {
                let base = y as usize * row_len + cx as usize * 4;
                for i in 0..cw as usize {
                    let idx = base + i * 4;
                    if idx + 4 <= frame.len() {
                        for channel in 0..4 {
                            sum[channel] += frame[idx + channel] as u64;
                        }
                        count += 1;
                    }
                }
            }
            if count > 0 {
                let avg = [
                    (sum[0] / count) as u8,
                    (sum[1] / count) as u8,
                    (sum[2] / count) as u8,
                    (sum[3] / count) as u8,
                ];
                for y in cy..cy + ch {
                    let base = y as usize * row_len + cx as usize * 4;
                    for i in 0..cw as usize {
                        let idx = base + i * 4;
                        if idx + 4 <= frame.len() {
                            frame[idx..idx + 4].copy_from_slice(&avg);
                        }
                    }
                }
            }
            cx += cw;
        }
        cy += ch;
    }
}

/// 把透明标注层（RGBA，source-over）叠加到帧上，输出不透明帧。
pub(super) fn blend_overlay(frame: &mut [u8], overlay: &[u8], pixels: usize) {
    for i in 0..pixels {
        let offset = i * 4;
        if offset + 4 > frame.len() || offset + 4 > overlay.len() {
            break;
        }
        let alpha = overlay[offset + 3] as u32;
        if alpha == 0 {
            continue;
        }
        if alpha == 255 {
            frame[offset..offset + 4].copy_from_slice(&overlay[offset..offset + 4]);
            frame[offset + 3] = 255;
            continue;
        }
        let inv = 255 - alpha;
        for channel in 0..3 {
            let src = overlay[offset + channel] as u32;
            let dst = frame[offset + channel] as u32;
            frame[offset + channel] = ((src * alpha + dst * inv + 127) / 255) as u8;
        }
        frame[offset + 3] = 255;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_nearest_downscales_blocks() {
        // 2x1 源图（红、蓝）缩到 4x2：左右两列分别保持红、蓝
        let src = vec![255u8, 0, 0, 255, 0, 0, 255, 255];
        let out = scale_rgba_nearest(&src, 2, 1, 4, 2);
        assert_eq!(out.len(), 4 * 2 * 4);
        let red = [255, 0, 0, 255];
        let blue = [0, 0, 255, 255];
        assert_eq!(&out[0..4], &red);
        assert_eq!(&out[4..8], &red);
        assert_eq!(&out[8..12], &blue);
        assert_eq!(&out[12..16], &blue);
        assert_eq!(&out[16..20], &red);
        assert_eq!(&out[28..32], &blue);
        assert_eq!(scale_rgba_nearest(&src, 2, 1, 2, 1), src);
    }

    #[test]
    fn unique_media_path_appends_suffix() {
        let dir = std::env::temp_dir().join(format!("kira-rec-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let first = unique_media_path(&dir, "rec", "mp4");
        assert_eq!(first.file_name().unwrap(), "rec.mp4");
        std::fs::write(&first, b"x").unwrap();
        let second = unique_media_path(&dir, "rec", "mp4");
        assert_eq!(second.file_name().unwrap(), "rec_2.mp4");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn gif_encoder_writes_gif_signature_and_reports_progress() {
        let dir = std::env::temp_dir().join(format!("kira-gif-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("out.gif");
        let frames = vec![vec![255u8; 4 * 4 * 4], vec![0u8; 4 * 4 * 4]];
        let mut progress = Vec::new();
        encode_media(
            &path,
            "gif",
            frames.len(),
            4,
            4,
            10,
            &mut |index| Ok(frames[index].clone()),
            &mut |done, total| progress.push((done, total)),
        )
        .unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert!(bytes.starts_with(b"GIF8"));
        assert_eq!(progress, vec![(1, 2), (2, 2)]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pixelate_rgba_averages_cells_and_fills_block() {
        // 2x2：左上黑、其余白；block=2 整块变平均色
        let mut frame = vec![
            0, 0, 0, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
        ];
        let mosaic = VideoMosaic {
            x: 0,
            y: 0,
            width: 2,
            height: 2,
            block: 2,
        };
        pixelate_rgba(&mut frame, 2, 2, &mosaic);
        let avg = ((3 * 255) / 4) as u8;
        for pixel in frame.chunks_exact(4) {
            assert_eq!(pixel, [avg, avg, avg, 255]);
        }
    }

    #[test]
    fn blend_overlay_respects_alpha() {
        let mut frame = vec![200u8, 100, 50, 255];
        let overlay = vec![0u8, 0, 255, 128];
        blend_overlay(&mut frame, &overlay, 1);
        assert_eq!(frame[0], ((0 * 128 + 200 * 127 + 127) / 255) as u8);
        assert_eq!(frame[1], ((0 * 128 + 100 * 127 + 127) / 255) as u8);
        assert_eq!(frame[2], ((255 * 128 + 50 * 127 + 127) / 255) as u8);
        assert_eq!(frame[3], 255);
        // 全透明不改变帧；全不透明直接覆盖
        let mut same = vec![10u8, 20, 30, 255];
        blend_overlay(&mut same, &[1, 2, 3, 0], 1);
        assert_eq!(same, vec![10, 20, 30, 255]);
        blend_overlay(&mut same, &[9, 8, 7, 255], 1);
        assert_eq!(same, vec![9, 8, 7, 255]);
    }
}
