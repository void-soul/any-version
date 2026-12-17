//! 离线 OCR 的图像预处理、检测框提取与 CTC 解码纯函数。
//!
//! 独立实现（仅使用 PP-OCR 公开的模型接口与参数），不依赖 OpenCV：
//! - 用双线性采样直接从原图构建模型输入张量（BGR、`/127.5 - 1`）；
//! - 检测概率图找连通域并预估文字行方向与旋转框；
//! - 识别输出按 CTC 贪心解码（字典来自模型元数据 `character`）。

pub struct BgrImage {
    pub width: usize,
    pub height: usize,
    pixels: Vec<u8>,
}

impl BgrImage {
    pub fn from_rgba(width: usize, height: usize, rgba: &[u8]) -> Option<Self> {
        let count = width.checked_mul(height)?;
        if width == 0 || height == 0 || rgba.len() < count * 4 {
            return None;
        }
        let mut pixels = Vec::with_capacity(count * 3);
        for px in rgba.chunks_exact(4).take(count) {
            pixels.push(px[2]);
            pixels.push(px[1]);
            pixels.push(px[0]);
        }
        Some(Self {
            width,
            height,
            pixels,
        })
    }

    /// 双线性采样（坐标为连续坐标，像素中心在 `(i + 0.5, j + 0.5)`），返回归一化 BGR。
    fn sample(&self, x: f64, y: f64) -> [f32; 3] {
        let max_x = (self.width - 1) as f64;
        let max_y = (self.height - 1) as f64;
        let sx = (x - 0.5).clamp(0.0, max_x);
        let sy = (y - 0.5).clamp(0.0, max_y);
        let x0 = sx.floor() as usize;
        let y0 = sy.floor() as usize;
        let x1 = (x0 + 1).min(self.width - 1);
        let y1 = (y0 + 1).min(self.height - 1);
        let fx = sx - x0 as f64;
        let fy = sy - y0 as f64;
        let mut out = [0.0f32; 3];
        for c in 0..3 {
            let p = |row: usize, col: usize| -> f64 {
                self.pixels[(row * self.width + col) * 3 + c] as f64
            };
            let top = p(y0, x0) * (1.0 - fx) + p(y0, x1) * fx;
            let bottom = p(y1, x0) * (1.0 - fx) + p(y1, x1) * fx;
            let value = top * (1.0 - fy) + bottom * fy;
            out[c] = (value / 127.5 - 1.0) as f32;
        }
        out
    }
}

/// 文字行仿射坐标系：从归一化 `(u, v)` 映射到原图坐标。
#[derive(Clone, Copy)]
pub struct Patch {
    pub ox: f64,
    pub oy: f64,
    pub ux: f64,
    pub uy: f64,
    pub vx: f64,
    pub vy: f64,
}

impl Patch {
    fn at(&self, u: f64, v: f64) -> (f64, f64) {
        (
            self.ox + u * self.ux + v * self.vx,
            self.oy + u * self.uy + v * self.vy,
        )
    }
}

#[derive(Clone, Copy)]
pub struct TextBox {
    pub patch: Patch,
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// 检测输入尺寸：最长边不超过 1600、小图最多放大 2 倍，宽高取 32 的倍数。
pub fn det_size(width: usize, height: usize) -> (usize, usize) {
    let max_side = width.max(height) as f64;
    let scale = (1600.0 / max_side).min(2.0).max(0.05);
    let round32 = |v: f64| (((v / 32.0).round() as usize).max(1)) * 32;
    (
        round32(width as f64 * scale),
        round32(height as f64 * scale),
    )
}

/// 构建检测模型输入 `[1, 3, det_h, det_w]`。
pub fn build_det_tensor(image: &BgrImage, det_w: usize, det_h: usize) -> Vec<f32> {
    let mut tensor = vec![0.0f32; 3 * det_h * det_w];
    let sx = image.width as f64 / det_w as f64;
    let sy = image.height as f64 / det_h as f64;
    for y in 0..det_h {
        for x in 0..det_w {
            let rgb = image.sample((x as f64 + 0.5) * sx, (y as f64 + 0.5) * sy);
            for c in 0..3 {
                tensor[(c * det_h + y) * det_w + x] = rgb[c];
            }
        }
    }
    tensor
}

fn dilate_mask(src: &[u8], width: usize, height: usize) -> Vec<u8> {
    let mut dst = vec![0u8; width * height];
    for y in 0..height {
        for x in 0..width {
            if src[y * width + x] == 0 {
                continue;
            }
            dst[y * width + x] = 1;
            if x + 1 < width {
                dst[y * width + x + 1] = 1;
            }
            if y + 1 < height {
                dst[(y + 1) * width + x] = 1;
            }
            if x + 1 < width && y + 1 < height {
                dst[(y + 1) * width + x + 1] = 1;
            }
        }
    }
    dst
}

/// 从检测概率图（`[det_h, det_w]`）提取文字行旋转框，坐标已换算回原图。
pub fn extract_boxes(
    prob: &[f32],
    det_w: usize,
    det_h: usize,
    orig_w: usize,
    orig_h: usize,
) -> Vec<TextBox> {
    if prob.len() < det_w * det_h || det_w == 0 || det_h == 0 {
        return Vec::new();
    }
    let raw: Vec<u8> = prob[..det_w * det_h]
        .iter()
        .map(|&value| u8::from(value > 0.3))
        .collect();
    let mut mask = dilate_mask(&raw, det_w, det_h);
    let mut boxes = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    let sx = orig_w as f64 / det_w as f64;
    let sy = orig_h as f64 / det_h as f64;
    for start in 0..det_w * det_h {
        if mask[start] == 0 {
            continue;
        }
        mask[start] = 0;
        stack.clear();
        stack.push(start);
        let mut pixels: Vec<usize> = Vec::new();
        let mut score = 0.0f64;
        while let Some(pos) = stack.pop() {
            pixels.push(pos);
            score += prob[pos] as f64;
            let x = pos % det_w;
            let y = pos / det_w;
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    let nx = x as i32 + dx;
                    let ny = y as i32 + dy;
                    if nx < 0 || ny < 0 || nx >= det_w as i32 || ny >= det_h as i32 {
                        continue;
                    }
                    let idx = ny as usize * det_w + nx as usize;
                    if mask[idx] != 0 {
                        mask[idx] = 0;
                        stack.push(idx);
                    }
                }
            }
        }
        let n = pixels.len();
        if n < 9 || score / (n as f64) < 0.5 {
            continue;
        }
        let (mut mx, mut my) = (0.0f64, 0.0f64);
        for &pos in &pixels {
            mx += (pos % det_w) as f64 + 0.5;
            my += (pos / det_w) as f64 + 0.5;
        }
        mx /= n as f64;
        my /= n as f64;
        let (mut sxx, mut syy, mut sxy) = (0.0f64, 0.0f64, 0.0f64);
        for &pos in &pixels {
            let dx = (pos % det_w) as f64 + 0.5 - mx;
            let dy = (pos / det_w) as f64 + 0.5 - my;
            sxx += dx * dx;
            syy += dy * dy;
            sxy += dx * dy;
        }
        let angle = 0.5 * (2.0 * sxy).atan2(sxx - syy);
        let (c, s) = (angle.cos(), angle.sin());
        let (mut u0, mut u1, mut v0, mut v1) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
        for &pos in &pixels {
            let x = (pos % det_w) as f64 + 0.5;
            let y = (pos / det_w) as f64 + 0.5;
            let u = x * c + y * s;
            let v = y * c - x * s;
            u0 = u0.min(u);
            u1 = u1.max(u);
            v0 = v0.min(v);
            v1 = v1.max(v);
        }
        let (w, h) = ((u1 - u0).max(1.0), (v1 - v0).max(1.0));
        if w.min(h) < 2.0 {
            continue;
        }
        let expand = 1.6 * w * h / (2.0 * (w + h));
        let u0 = u0 - expand;
        let u1 = u1 + expand;
        let v0 = v0 - expand;
        let v1 = v1 + expand;
        let det_patch = Patch {
            ox: u0 * c - v0 * s,
            oy: u0 * s + v0 * c,
            ux: (u1 - u0) * c,
            uy: (u1 - u0) * s,
            vx: -(v1 - v0) * s,
            vy: (v1 - v0) * c,
        };
        let patch = Patch {
            ox: det_patch.ox * sx,
            oy: det_patch.oy * sy,
            ux: det_patch.ux * sx,
            uy: det_patch.uy * sy,
            vx: det_patch.vx * sx,
            vy: det_patch.vy * sy,
        };
        let corners = [
            patch.at(0.0, 0.0),
            patch.at(1.0, 0.0),
            patch.at(0.0, 1.0),
            patch.at(1.0, 1.0),
        ];
        let left = corners.iter().map(|p| p.0).fold(f64::MAX, f64::min);
        let right = corners.iter().map(|p| p.0).fold(f64::MIN, f64::max);
        let top = corners.iter().map(|p| p.1).fold(f64::MAX, f64::min);
        let bottom = corners.iter().map(|p| p.1).fold(f64::MIN, f64::max);
        let left = left.clamp(0.0, orig_w as f64);
        let top = top.clamp(0.0, orig_h as f64);
        let right = right.clamp(0.0, orig_w as f64);
        let bottom = bottom.clamp(0.0, orig_h as f64);
        if right - left < 2.0 || bottom - top < 2.0 {
            continue;
        }
        boxes.push(TextBox {
            patch,
            left: left.floor() as i32,
            top: top.floor() as i32,
            right: right.ceil() as i32,
            bottom: bottom.ceil() as i32,
        });
        if boxes.len() >= 1500 {
            break;
        }
    }
    boxes
}

/// 把检测框按视觉行分组并排序（行内从左到右）。
pub fn order_boxes(boxes: Vec<TextBox>) -> Vec<Vec<TextBox>> {
    let mut sorted = boxes;
    sorted.sort_by(|a, b| a.top.cmp(&b.top).then(a.left.cmp(&b.left)));
    let mut rows: Vec<Vec<TextBox>> = Vec::new();
    for item in sorted {
        let placed = if let Some(row) = rows.last_mut() {
            let row_top = row.iter().map(|b| b.top).min().unwrap_or(item.top);
            let row_bottom = row.iter().map(|b| b.bottom).max().unwrap_or(item.bottom);
            let height = row
                .iter()
                .map(|b| b.bottom - b.top)
                .min()
                .unwrap_or(1)
                .min(item.bottom - item.top)
                .max(1);
            let overlap = row_bottom.min(item.bottom) - row_top.max(item.top);
            overlap as f64 / height as f64 > 0.5
        } else {
            false
        };
        if placed {
            if let Some(row) = rows.last_mut() {
                row.push(item);
                continue;
            }
        }
        rows.push(vec![item]);
    }
    for row in rows.iter_mut() {
        row.sort_by(|a, b| a.left.cmp(&b.left));
    }
    rows
}

fn patch_lengths(patch: &Patch) -> (f64, f64) {
    let w = (patch.ux * patch.ux + patch.uy * patch.uy).sqrt().max(1e-6);
    let h = (patch.vx * patch.vx + patch.vy * patch.vy).sqrt().max(1e-6);
    (w, h)
}

/// 分类/识别模型输入宽度（高固定 48，内容宽度按文字行宽高比计算）。
pub fn cls_content_width(patch: &Patch) -> usize {
    let (w, h) = patch_lengths(patch);
    ((48.0 * w / h).ceil() as usize).clamp(1, 192)
}

pub fn rec_widths(patch: &Patch) -> (usize, usize) {
    let (w, h) = patch_lengths(patch);
    let needed = ((48.0 * w / h).ceil() as usize).clamp(1, 2048);
    let width = needed.max(320);
    (width, needed.min(width))
}

/// 采样文字行张量 `[3, 48, width]`（仅前 `content` 列有内容，其余补 0）。
pub fn sample_line(
    image: &BgrImage,
    patch: &Patch,
    height: usize,
    width: usize,
    content: usize,
    flip: bool,
) -> Vec<f32> {
    let mut tensor = vec![0.0f32; 3 * height * width];
    let content = content.clamp(1, width);
    for y in 0..height {
        for x in 0..content {
            let mut u = (x as f64 + 0.5) / content as f64;
            let mut v = (y as f64 + 0.5) / height as f64;
            if flip {
                u = 1.0 - u;
                v = 1.0 - v;
            }
            let (px, py) = patch.at(u, v);
            let bgr = image.sample(px, py);
            for c in 0..3 {
                tensor[(c * height + y) * width + x] = bgr[c];
            }
        }
    }
    tensor
}

/// CTC 贪心解码：忽略 blank（索引 0）并合并相邻重复字符，平均置信度低于 0.5 丢弃。
pub fn decode_ctc(
    data: &[f32],
    shape: &[i64],
    alphabet: &[String],
) -> Result<Option<(String, f32)>, String> {
    if shape.len() != 3 || shape[0] != 1 {
        return Err(format!("识别输出形状异常: {shape:?}"));
    }
    let steps = shape[1].max(0) as usize;
    let classes = shape[2].max(0) as usize;
    if classes != alphabet.len() || data.len() < steps * classes {
        return Err(format!(
            "识别字典长度不匹配: 模型 {} 类，字典 {} 项",
            classes,
            alphabet.len()
        ));
    }
    let mut text = String::new();
    let mut score = 0.0f32;
    let mut count = 0usize;
    let mut previous = usize::MAX;
    for t in 0..steps {
        let row = &data[t * classes..(t + 1) * classes];
        let mut best_idx = 0usize;
        let mut best = f32::MIN;
        for (idx, &value) in row.iter().enumerate() {
            if value > best {
                best = value;
                best_idx = idx;
            }
        }
        if best_idx != 0 && best_idx != previous {
            if let Some(ch) = alphabet.get(best_idx) {
                text.push_str(ch);
                score += best;
                count += 1;
            }
        }
        previous = best_idx;
    }
    if count == 0 {
        return Ok(None);
    }
    let mean = score / count as f32;
    let text = text.trim().to_string();
    if text.is_empty() || mean < 0.5 {
        Ok(None)
    } else {
        Ok(Some((text, mean)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn det_size_rounds_to_multiples_of_32_and_caps_long_side() {
        assert_eq!(det_size(1920, 1080), (1600, 896));
        assert_eq!(det_size(100, 50), (192, 96));
        let (w, h) = det_size(3840, 2160);
        assert!(w.max(h) <= 1600);
        assert_eq!((w % 32, h % 32), (0, 0));
    }

    #[test]
    fn from_rgba_converts_bgr_and_rejects_invalid() {
        let img = BgrImage::from_rgba(1, 1, &[10, 20, 30, 255]).expect("valid");
        assert_eq!(img.pixels, vec![30, 20, 10]);
        assert!(BgrImage::from_rgba(2, 1, &[0, 0, 0, 255]).is_none());
    }

    #[test]
    fn decode_ctc_drops_blank_duplicates_and_low_confidence() {
        let alphabet: Vec<String> = vec!["", "a", "b", " "]
            .into_iter()
            .map(String::from)
            .collect();
        let data = vec![
            0.1, 0.9, 0.0, 0.0, // a
            0.1, 0.9, 0.0, 0.0, // duplicate a
            0.9, 0.0, 0.1, 0.0, // blank
            0.0, 0.1, 0.8, 0.1, // b
            0.1, 0.1, 0.1, 0.7, // space
        ];
        let (text, score) = decode_ctc(&data, &[1, 5, 4], &alphabet)
            .expect("shape ok")
            .expect("text");
        assert_eq!(text, "ab");
        assert!(score > 0.5);
        let low = vec![0.9, 0.1, 0.0, 0.0];
        assert!(decode_ctc(&low, &[1, 1, 4], &alphabet).unwrap().is_none());
        assert!(decode_ctc(&low, &[1, 1, 3], &alphabet).is_err());
    }

    #[test]
    fn extract_boxes_finds_text_region_and_ignores_empty() {
        let (w, h) = (64usize, 32usize);
        let empty = vec![0.0f32; w * h];
        assert!(extract_boxes(&empty, w, h, 128, 64).is_empty());
        let mut prob = vec![0.0f32; w * h];
        for y in 10..16 {
            for x in 8..40 {
                prob[y * w + x] = 0.9;
            }
        }
        let boxes = extract_boxes(&prob, w, h, 128, 64);
        assert_eq!(boxes.len(), 1);
        let b = boxes[0];
        assert!(b.left >= 0 && b.right <= 128 && b.top >= 0 && b.bottom <= 64);
        assert!(b.right - b.left > 40);
        assert!(b.bottom - b.top > 8);
    }

    #[test]
    fn order_boxes_groups_same_row_left_to_right() {
        let patch = Patch {
            ox: 0.0,
            oy: 0.0,
            ux: 10.0,
            uy: 0.0,
            vx: 0.0,
            vy: 10.0,
        };
        let make = |left: i32, top: i32| TextBox {
            patch,
            left,
            top,
            right: left + 10,
            bottom: top + 10,
        };
        let rows = order_boxes(vec![make(100, 20), make(10, 21), make(50, 80)]);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0][0].left, 10);
        assert_eq!(rows[0][1].left, 100);
        assert_eq!(rows[1][0].left, 50);
    }
}
