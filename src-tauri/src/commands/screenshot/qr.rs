//! 二维码解析：复用 rqrr 在解码后的截图上检测并识别二维码内容。
//!
//! rqrr 默认只做单次灰度阈值化，遇到深底亮码（反色）、极小二维码或透明边角
//! 容易漏检，且内部存在 panic 路径。这里改为多轮尝试：白底合成 → 原图 /
//! 反相 → 小图放大，并用 `catch_unwind` 隔离异常，确保不会导致整条命令失败。
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::time::Instant;

use image::imageops::FilterType;
use image::{DynamicImage, GrayImage, Luma};

use super::ScreenshotOcrResult;

/// 超过该边长（像素）的图片不再做放大尝试，避免大选区放大后耗时/占用过高。
const UPSCALE_MAX_DIM: u32 = 1024;

/// 解析 PNG 字节中的二维码，返回 `engine=qr` 的 OCR 结果（不启动 OCR 引擎）。
pub(super) fn scan_qr_png(bytes: &[u8]) -> Result<ScreenshotOcrResult, String> {
    let img = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
        .map_err(|e| format!("解析 PNG 失败: {e}"))?;
    let started = Instant::now();
    let (width, height) = (img.width(), img.height());
    let qr_codes = decode_qr_image(&img);
    crate::exit_log::exit_log(&format!(
        "[截图] 二维码识别完成 数量={} 尺寸={width}x{height} 耗时={}ms",
        qr_codes.len(),
        started.elapsed().as_millis()
    ));
    Ok(ScreenshotOcrResult {
        text: String::new(),
        engine: "qr".to_string(),
        fallback: None,
        qr_codes,
    })
}

/// 从图像中识别全部二维码内容（按检测顺序去重，保持首次出现顺序）。
/// 依次尝试原图、反相，以及小图最近邻放大 3x 的正反相；命中即停止。
pub(super) fn decode_qr_image(img: &DynamicImage) -> Vec<String> {
    let gray = to_luma_on_white(img);
    let max_dim = gray.width().max(gray.height());
    let mut out: Vec<String> = Vec::new();
    if merge_unique(&mut out, try_scan(&gray)) {
        return out;
    }
    let inverted = invert_gray(&gray);
    if merge_unique(&mut out, try_scan(&inverted)) {
        return out;
    }
    if max_dim > 0 && max_dim <= UPSCALE_MAX_DIM {
        let wide = upscale_gray(&gray, 3, FilterType::Nearest);
        if merge_unique(&mut out, try_scan(&wide)) {
            return out;
        }
        let wide_inverted = invert_gray(&wide);
        if merge_unique(&mut out, try_scan(&wide_inverted)) {
            return out;
        }
    }
    out
}

/// 透明像素按白色合成后转灰度（避免形状裁剪出的透明角落被当成黑色干扰阈值）。
fn to_luma_on_white(img: &DynamicImage) -> GrayImage {
    let rgba = img.to_rgba8();
    let (width, height) = rgba.dimensions();
    GrayImage::from_fn(width, height, |x, y| {
        let px = rgba.get_pixel(x, y);
        let luma = (299u32 * px[0] as u32 + 587u32 * px[1] as u32 + 114u32 * px[2] as u32) / 1000;
        let alpha = px[3] as u32;
        let blended = (luma * alpha + 255 * (255 - alpha)) / 255;
        Luma([blended.min(255) as u8])
    })
}

fn invert_gray(gray: &GrayImage) -> GrayImage {
    let mut out = gray.clone();
    for px in out.pixels_mut() {
        px[0] = 255 - px[0];
    }
    out
}

fn upscale_gray(gray: &GrayImage, factor: u32, filter: FilterType) -> GrayImage {
    image::imageops::resize(
        gray,
        gray.width().saturating_mul(factor),
        gray.height().saturating_mul(factor),
        filter,
    )
}

fn merge_unique(out: &mut Vec<String>, found: Vec<String>) -> bool {
    for content in found {
        if !out.contains(&content) {
            out.push(content);
        }
    }
    !out.is_empty()
}

/// 单轮检测：rqrr 内部有 panic 分支，异常时只记日志并返回空结果。
fn try_scan(gray: &GrayImage) -> Vec<String> {
    match catch_unwind(AssertUnwindSafe(|| scan_gray(gray))) {
        Ok(found) => found,
        Err(_) => {
            crate::exit_log::exit_log("[截图] 二维码检测内部异常，跳过本轮");
            Vec::new()
        }
    }
}

fn scan_gray(gray: &GrayImage) -> Vec<String> {
    let mut prepared = rqrr::PreparedImage::prepare(gray.clone());
    let grids = prepared.detect_grids();
    let mut out: Vec<String> = Vec::new();
    for grid in grids {
        if let Ok((_meta, content)) = grid.decode() {
            if !content.is_empty() && !out.contains(&content) {
                out.push(content);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture_rows() -> Vec<&'static str> {
        include_str!("../../../tests/fixtures/qr-rqrr.txt")
            .lines()
            .filter(|line| !line.starts_with('#') && !line.is_empty())
            .collect()
    }

    /// 按每模块像素绘制测试二维码（先 8x 高分辨率再双线性缩放，模拟屏幕抗锯齿）。
    fn render_fixture(module_px: f64, quiet_modules: f64, invert: bool) -> GrayImage {
        let rows = fixture_rows();
        assert_eq!(rows.len(), 21);
        let total = (rows.len() as f64 + quiet_modules * 2.0) * module_px;
        let out_size = total.round().max(1.0) as u32;
        let hi = 8u32;
        let hi_modules = rows.len() as u32 + (quiet_modules * 2.0).round() as u32;
        let hi_size = hi_modules * hi;
        let bg = if invert { 0u8 } else { 255u8 };
        let mut big = GrayImage::from_pixel(hi_size, hi_size, Luma([bg]));
        let quiet = (quiet_modules * hi as f64).round() as u32;
        for (y, row) in rows.iter().enumerate() {
            for (x, cell) in row.as_bytes().iter().enumerate() {
                let black = *cell == b'1';
                let value = if black { !invert } else { invert };
                let v = if value { 0u8 } else { 255u8 };
                for dy in 0..hi {
                    for dx in 0..hi {
                        big.put_pixel(
                            quiet + x as u32 * hi + dx,
                            quiet + y as u32 * hi + dy,
                            Luma([v]),
                        );
                    }
                }
            }
        }
        if out_size == hi_size {
            big
        } else {
            image::imageops::resize(&big, out_size, out_size, FilterType::Triangle)
        }
    }

    fn fixture_qr_image() -> DynamicImage {
        DynamicImage::ImageLuma8(render_fixture(8.0, 4.0, false))
    }

    fn place_qr(canvas: &mut GrayImage, qr: &GrayImage, offset_x: u32, offset_y: u32) {
        for y in 0..qr.height() {
            for x in 0..qr.width() {
                canvas.put_pixel(offset_x + x, offset_y + y, *qr.get_pixel(x, y));
            }
        }
    }

    #[test]
    fn decodes_qr_from_fixture_image() {
        let codes = decode_qr_image(&fixture_qr_image());
        assert!(
            codes.iter().any(|content| content == "rqrr"),
            "decoded: {codes:?}"
        );
    }

    #[test]
    fn returns_empty_for_blank_image() {
        let blank = DynamicImage::ImageLuma8(GrayImage::from_pixel(64, 64, Luma([255])));
        assert!(decode_qr_image(&blank).is_empty());
    }

    #[test]
    fn decodes_inverted_qr() {
        let img = DynamicImage::ImageLuma8(render_fixture(5.2, 4.0, true));
        let codes = decode_qr_image(&img);
        assert!(
            codes.iter().any(|content| content == "rqrr"),
            "decoded: {codes:?}"
        );
    }

    #[test]
    fn decodes_small_fractional_qr_via_upscale() {
        let qr = render_fixture(2.5, 4.0, false);
        let mut canvas = GrayImage::from_pixel(320, 200, Luma([245]));
        place_qr(&mut canvas, &qr, 40, 30);
        let codes = decode_qr_image(&DynamicImage::ImageLuma8(canvas));
        assert!(
            codes.iter().any(|content| content == "rqrr"),
            "decoded: {codes:?}"
        );
    }

    #[test]
    fn decodes_small_inverted_qr() {
        let qr = render_fixture(2.5, 4.0, true);
        let mut canvas = GrayImage::from_pixel(320, 200, Luma([18]));
        place_qr(&mut canvas, &qr, 40, 30);
        let codes = decode_qr_image(&DynamicImage::ImageLuma8(canvas));
        assert!(
            codes.iter().any(|content| content == "rqrr"),
            "decoded: {codes:?}"
        );
    }

    #[test]
    fn transparent_pixels_composite_on_white() {
        let mut rgba = image::RgbaImage::from_pixel(4, 4, image::Rgba([0, 0, 0, 0]));
        rgba.put_pixel(1, 1, image::Rgba([0, 0, 0, 255]));
        let gray = to_luma_on_white(&DynamicImage::ImageRgba8(rgba));
        assert_eq!(gray.get_pixel(0, 0)[0], 255);
        assert_eq!(gray.get_pixel(1, 1)[0], 0);
    }
}
