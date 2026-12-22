//! 长截图帧拼接的纯函数：相邻帧重叠匹配与追加新行，便于脱离窗口环境做单元测试。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FrameMatch {
    /// 与上一帧基本相同（通常表示已滚动到底部）。
    Identical,
    /// 内容向上滚动了 `new_rows` 像素，新帧底部 `new_rows` 行是新增内容。
    Scrolled { new_rows: u32 },
    /// 找不到重叠区域（画面跳变/动画/滚动过大）。
    NoMatch,
}

/// 行匹配时忽略的左右边缘比例（每侧 5%，滚动条/边框常位于边缘）。
const EDGE_IGNORE_DIV: usize = 20;
/// 单行允许的不同像素比例。
const ROW_DIFF_DIV: usize = 20;
/// 重叠检测采样行数。
const SHIFT_SAMPLE_ROWS: usize = 12;
/// 快速判同采样行数。
const IDENTICAL_SAMPLE_ROWS: usize = 24;

fn rows_match(prev: &[u8], prev_row: usize, next: &[u8], next_row: usize, width: u32) -> bool {
    let row_len = width as usize * 4;
    let a = &prev[prev_row * row_len..(prev_row + 1) * row_len];
    let b = &next[next_row * row_len..(next_row + 1) * row_len];
    if a == b {
        return true;
    }
    let cols = width as usize;
    if cols == 0 {
        return false;
    }
    let edge = cols / EDGE_IGNORE_DIV;
    let start = edge;
    let end = cols.saturating_sub(edge).max(start + 1).min(cols);
    let span = end - start;
    let allowed = span / ROW_DIFF_DIV;
    let mut diffs = 0usize;
    for col in start..end {
        let off = col * 4;
        if a[off..off + 4] != b[off..off + 4] {
            diffs += 1;
            if diffs > allowed {
                return false;
            }
        }
    }
    true
}

/// 比较相邻两帧，推断页面向下滚动了多少像素（纯函数）。
/// 返回最佳匹配位移；容忍边缘滚动条、少量像素差异与部分固定区域，无重叠时返回 `NoMatch`。
pub(super) fn find_scroll_shift(prev: &[u8], next: &[u8], width: u32, height: u32) -> FrameMatch {
    let row_bytes = width as usize * 4;
    let expected = row_bytes * height as usize;
    if width == 0 || height < 16 || prev.len() != expected || next.len() != expected {
        return FrameMatch::NoMatch;
    }
    if prev == next {
        return FrameMatch::Identical;
    }
    let h = height as usize;
    let identical = (0..IDENTICAL_SAMPLE_ROWS).all(|k| {
        let r = k * (h - 1) / (IDENTICAL_SAMPLE_ROWS - 1);
        rows_match(prev, r, next, r, width)
    });
    if identical {
        return FrameMatch::Identical;
    }
    const MIN_OVERLAP: u32 = 16;
    let mut best: Option<(usize, u32)> = None;
    for shift in (1..=height - MIN_OVERLAP).rev() {
        let overlap = height - shift;
        let samples = SHIFT_SAMPLE_ROWS.min(overlap as usize).max(1);
        let required = samples - samples / 3;
        let mut matched = 0usize;
        for k in 0..samples {
            let next_row = if samples <= 1 {
                0
            } else {
                k * (overlap as usize - 1) / (samples - 1)
            };
            if rows_match(prev, next_row + shift as usize, next, next_row, width) {
                matched += 1;
            } else if matched + (samples - k - 1) < required {
                break;
            }
        }
        if matched >= required {
            if matched == samples {
                return FrameMatch::Scrolled { new_rows: shift };
            }
            if best.is_none_or(|(best_matched, _)| matched > best_matched) {
                best = Some((matched, shift));
            }
        }
    }
    match best {
        Some((_, new_rows)) => FrameMatch::Scrolled { new_rows },
        None => FrameMatch::NoMatch,
    }
}

/// 把新帧底部 `new_rows` 行追加到合成图末尾（最多追加 `remaining` 行，截断时取紧邻合成图末尾的
/// 前 `remaining` 行），返回实际追加行数。
pub(super) fn append_new_rows(
    composite: &mut Vec<u8>,
    frame: &[u8],
    width: u32,
    height: u32,
    new_rows: u32,
    remaining: u32,
) -> u32 {
    let row_bytes = width as usize * 4;
    let new_rows = new_rows.min(height);
    let take = new_rows.min(remaining);
    if take == 0 {
        return 0;
    }
    let start = (height - new_rows) as usize * row_bytes;
    let end = start + take as usize * row_bytes;
    if end > frame.len() {
        return 0;
    }
    composite.extend_from_slice(&frame[start..end]);
    take
}

/// 累计一帧后的拼接结果（手动滚动长截图状态机复用，便于单测）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum IngestOutcome {
    Identical,
    NoMatch,
    Scrolled { appended: u32, total_height: u32 },
}

/// 逐帧累加长图：保存上一帧与已拼接画面，支持按最大高度截断。
pub(super) struct LongShotAccumulator {
    width: u32,
    frame_height: u32,
    frames: u32,
    prev: Vec<u8>,
    composite: Vec<u8>,
}

impl LongShotAccumulator {
    pub fn new(width: u32, frame_height: u32, first_frame: Vec<u8>) -> Self {
        let mut prev = Vec::new();
        prev.extend_from_slice(&first_frame);
        let mut composite = Vec::new();
        composite.extend_from_slice(&first_frame);
        Self {
            width,
            frame_height,
            frames: 1,
            prev,
            composite,
        }
    }

    pub fn frames(&self) -> u32 {
        self.frames
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    /// 当前已拼接画面的像素数据（RGBA，行优先）。
    pub fn composite(&self) -> &[u8] {
        &self.composite
    }

    pub fn height(&self) -> u32 {
        let row = self.width as usize * 4;
        if row == 0 {
            0
        } else {
            (self.composite.len() / row) as u32
        }
    }

    pub fn ingest(&mut self, frame: &[u8], max_height: u32) -> IngestOutcome {
        match find_scroll_shift(&self.prev, frame, self.width, self.frame_height) {
            FrameMatch::Identical => IngestOutcome::Identical,
            FrameMatch::NoMatch => {
                self.prev.clear();
                self.prev.extend_from_slice(frame);
                IngestOutcome::NoMatch
            }
            FrameMatch::Scrolled { new_rows } => {
                let current = self.height();
                let remaining = max_height.saturating_sub(current);
                let appended = append_new_rows(
                    &mut self.composite,
                    frame,
                    self.width,
                    self.frame_height,
                    new_rows,
                    remaining,
                );
                self.prev.clear();
                self.prev.extend_from_slice(frame);
                self.frames = self.frames.saturating_add(1);
                IngestOutcome::Scrolled {
                    appended,
                    total_height: self.height(),
                }
            }
        }
    }

    pub fn into_composite(self) -> Vec<u8> {
        self.composite
    }
}

/// 把当前拼接结果按比例缩小为 RGBA 缩略图（最近邻采样，不放大），返回 (宽, 高, 像素)。
pub(super) fn preview_rgba(
    composite: &[u8],
    width: u32,
    height: u32,
    max_w: u32,
    max_h: u32,
) -> (u32, u32, Vec<u8>) {
    let row_bytes = width as usize * 4;
    if row_bytes == 0 || max_w == 0 || max_h == 0 {
        return (0, 0, Vec::new());
    }
    let rows = (composite.len() / row_bytes).min(height as usize) as u32;
    if rows == 0 {
        return (0, 0, Vec::new());
    }
    let scale = (max_w as f64 / width as f64)
        .min(max_h as f64 / rows as f64)
        .min(1.0);
    let out_w = ((width as f64 * scale).round() as u32).clamp(1, width.min(max_w));
    let out_h = ((rows as f64 * scale).round() as u32).clamp(1, rows.min(max_h));
    let mut out = Vec::with_capacity(out_w as usize * out_h as usize * 4);
    for oy in 0..out_h {
        let sy = ((oy as u64 * rows as u64) / out_h as u64) as usize;
        let src_row = sy * row_bytes;
        for ox in 0..out_w {
            let sx = ((ox as u64 * width as u64) / out_w as u64) as usize;
            let off = src_row + sx * 4;
            out.extend_from_slice(&composite[off..off + 4]);
        }
    }
    (out_w, out_h, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row_pixels(row: u32, width: u32) -> Vec<u8> {
        let mut out = Vec::with_capacity(width as usize * 4);
        for col in 0..width {
            out.extend_from_slice(&[
                (row & 0xff) as u8,
                (row >> 8) as u8,
                (col & 0xff) as u8,
                255,
            ]);
        }
        out
    }

    fn frame_from_rows(rows: impl Iterator<Item = u32>, width: u32) -> Vec<u8> {
        let mut out = Vec::new();
        for r in rows {
            out.extend_from_slice(&row_pixels(r, width));
        }
        out
    }

    #[test]
    fn detects_scroll_shift_and_ignores_identical_frames() {
        let width = 8u32;
        let height = 100u32;
        let prev = frame_from_rows(0..height, width);
        let next = frame_from_rows(30..130, width);
        assert_eq!(
            find_scroll_shift(&prev, &prev, width, height),
            FrameMatch::Identical
        );
        assert_eq!(
            find_scroll_shift(&prev, &next, width, height),
            FrameMatch::Scrolled { new_rows: 30 }
        );
    }

    #[test]
    fn reports_no_match_for_unrelated_frames() {
        let width = 8u32;
        let height = 64u32;
        let prev = frame_from_rows(0..height, width);
        let next = frame_from_rows((0..height).map(|r| 1000 + r * 7), width);
        assert_eq!(
            find_scroll_shift(&prev, &next, width, height),
            FrameMatch::NoMatch
        );
    }

    #[test]
    fn tolerates_static_header_and_scrollbar_columns() {
        let width = 40u32;
        let height = 100u32;
        let header_rows = 16u32;
        let mut prev = Vec::new();
        let mut next = Vec::new();
        for r in 0..height {
            if r < header_rows {
                prev.extend_from_slice(&row_pixels(9000 + r, width));
                next.extend_from_slice(&row_pixels(9000 + r, width));
            } else {
                prev.extend_from_slice(&row_pixels(r - header_rows, width));
                next.extend_from_slice(&row_pixels(r - header_rows + 20, width));
            }
        }
        let row_bytes = width as usize * 4;
        for r in 0..height as usize {
            for col in (width as usize - 2)..width as usize {
                let off = r * row_bytes + col * 4;
                prev[off] = r as u8;
                next[off] = (r as u8).wrapping_mul(3);
            }
        }
        assert_eq!(
            find_scroll_shift(&prev, &next, width, height),
            FrameMatch::Scrolled { new_rows: 20 }
        );
    }

    #[test]
    fn appends_only_new_bottom_rows_and_respects_limit() {
        let width = 4u32;
        let height = 10u32;
        let prev = frame_from_rows(0..height, width);
        let next = frame_from_rows(4..14, width);
        let mut composite = prev.clone();
        let appended = append_new_rows(&mut composite, &next, width, height, 4, 100);
        assert_eq!(appended, 4);
        assert_eq!(composite, frame_from_rows(0..14, width));
        let appended = append_new_rows(&mut composite, &next, width, height, 4, 2);
        assert_eq!(appended, 2);
        assert_eq!(composite.len(), (14 + 2) as usize * width as usize * 4);
    }

    #[test]
    fn empty_inputs_do_not_panic() {
        assert_eq!(find_scroll_shift(&[], &[], 0, 0), FrameMatch::NoMatch);
        let mut composite = Vec::new();
        assert_eq!(append_new_rows(&mut composite, &[], 4, 10, 5, 10), 0);
    }

    #[test]
    fn accumulator_merges_scrolled_frames_and_ignores_unchanged() {
        let width = 8u32;
        let height = 100u32;
        let first = frame_from_rows(0..height, width);
        let mut acc = LongShotAccumulator::new(width, height, first);
        assert_eq!(acc.frames(), 1);
        assert_eq!(acc.height(), height);

        let second = frame_from_rows(30..130, width);
        assert_eq!(
            acc.ingest(&second, 20000),
            IngestOutcome::Scrolled {
                appended: 30,
                total_height: 130
            }
        );
        assert_eq!(acc.frames(), 2);
        assert_eq!(acc.ingest(&second, 20000), IngestOutcome::Identical);
        assert_eq!(acc.frames(), 2);

        let third = frame_from_rows(60..160, width);
        assert_eq!(
            acc.ingest(&third, 20000),
            IngestOutcome::Scrolled {
                appended: 30,
                total_height: 160
            }
        );
        let unrelated = frame_from_rows((0..height).map(|r| 5000 + r * 3), width);
        assert_eq!(acc.ingest(&unrelated, 20000), IngestOutcome::NoMatch);
        assert_eq!(acc.frames(), 3);
        // 画面跳变后以新帧作为上一帧，后续正常滚动仍可继续追加
        let after_jump = frame_from_rows((10..110).map(|r| 5000 + r * 3), width);
        assert_eq!(
            acc.ingest(&after_jump, 20000),
            IngestOutcome::Scrolled {
                appended: 10,
                total_height: 170
            }
        );
        assert_eq!(acc.height(), 170);
        assert_eq!(acc.frames(), 4);
    }

    #[test]
    fn preview_downscales_composite_and_preserves_pixels() {
        let width = 8u32;
        let height = 100u32;
        let composite = frame_from_rows(0..height, width);
        let (pw, ph, data) = preview_rgba(&composite, width, height, 4, 50);
        assert_eq!((pw, ph), (4, 50));
        assert_eq!(data.len(), 4 * 50 * 4);
        assert_eq!(&data[0..4], &row_pixels(0, width)[0..4]);
        let last_src_row = ((49u64 * 100) / 50) as u32;
        let last_off = 49 * 4 * 4;
        assert_eq!(
            &data[last_off..last_off + 4],
            &row_pixels(last_src_row, width)[0..4]
        );
    }

    #[test]
    fn preview_handles_small_and_empty_inputs() {
        let (w, h, data) = preview_rgba(&[], 0, 0, 10, 10);
        assert_eq!((w, h), (0, 0));
        assert!(data.is_empty());
        let width = 4u32;
        let height = 10u32;
        let composite = frame_from_rows(0..height, width);
        let (w, h, data) = preview_rgba(&composite, width, height, 100, 100);
        assert_eq!((w, h), (4, 10));
        assert_eq!(data, composite);
    }

    #[test]
    fn accumulator_respects_max_height() {
        let width = 4u32;
        let height = 100u32;
        let first = frame_from_rows(0..height, width);
        let mut acc = LongShotAccumulator::new(width, height, first);
        let second = frame_from_rows(30..130, width);
        assert_eq!(
            acc.ingest(&second, 140),
            IngestOutcome::Scrolled {
                appended: 30,
                total_height: 130
            }
        );
        assert_eq!(acc.frames(), 2);
        let third = frame_from_rows(60..160, width);
        assert_eq!(
            acc.ingest(&third, 140),
            IngestOutcome::Scrolled {
                appended: 10,
                total_height: 140
            }
        );
        assert_eq!(acc.frames(), 3);
        let fourth = frame_from_rows(90..190, width);
        assert_eq!(
            acc.ingest(&fourth, 140),
            IngestOutcome::Scrolled {
                appended: 0,
                total_height: 140
            }
        );
        assert_eq!(acc.height(), 140);
        assert_eq!(acc.into_composite(), frame_from_rows(0..140, width));
    }
}
