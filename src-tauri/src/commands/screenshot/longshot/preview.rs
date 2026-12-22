//! 长截图实时预览的缩略图编码：把当前拼接结果缩放并编码为 base64 PNG，
//! 随 `started` / `progress` 事件发给浮层显示。
use base64::Engine;

use super::super::capture::encode_png_fast;
use super::super::longshot_stitch::{preview_rgba, LongShotAccumulator};

/// 实时预览缩略图最大宽/高（物理像素，保持拼接图长宽比）。
const PREVIEW_MAX_W: u32 = 240;
const PREVIEW_MAX_H: u32 = 640;

/// 生成当前拼接结果的缩略预览（base64 PNG）；失败只记日志并返回 None。
pub(super) fn encode_preview(acc: &LongShotAccumulator) -> Option<String> {
    let (pw, ph, rgba) = preview_rgba(
        acc.composite(),
        acc.width(),
        acc.height(),
        PREVIEW_MAX_W,
        PREVIEW_MAX_H,
    );
    if pw == 0 || ph == 0 {
        return None;
    }
    match encode_png_fast(rgba, pw, ph) {
        Ok(png) => Some(base64::engine::general_purpose::STANDARD.encode(png)),
        Err(err) => {
            crate::exit_log::exit_log(&format!("[截图] 生成长截图实时预览失败: {err}"));
            None
        }
    }
}
