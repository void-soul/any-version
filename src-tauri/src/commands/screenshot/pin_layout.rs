//! 贴图窗口初始尺寸与位置计算：图片默认按物理像素 1:1 显示，
//! 超过所在显示器工作区的 75% 时等比缩小，锚点居中并夹取在工作区内。
//!
//! 纯计算、无平台依赖，方便在 200% 缩放 / 多显示器下用单测覆盖边界。

/// 显示器工作区（物理像素，已排除任务栏）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkArea {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// 贴图窗口的初始物理位置与尺寸。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PinPlacement {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// 贴图预览最多占工作区的比例（宽高分别约束）。
const MAX_PREVIEW_NUM: u64 = 3;
const MAX_PREVIEW_DEN: u64 = 4;

/// 计算贴图预览尺寸与位置。
///
/// - `natural_w/h`：图片像素尺寸；
/// - `work`：贴图锚点所在显示器的工作区（物理像素）；
/// - `anchor_x/y`：期望的贴图中心点（选区中心或光标位置）。
///
/// 不放大图片；只有超过工作区 75% 时才等比缩小；结果窗口整体夹在工作区内。
pub fn fit_preview(
    natural_w: u32,
    natural_h: u32,
    work: WorkArea,
    anchor_x: i32,
    anchor_y: i32,
) -> PinPlacement {
    let nw = natural_w.max(1) as f64;
    let nh = natural_h.max(1) as f64;
    let max_w =
        ((work.width as f64) * (MAX_PREVIEW_NUM as f64) / (MAX_PREVIEW_DEN as f64)).max(1.0);
    let max_h =
        ((work.height as f64) * (MAX_PREVIEW_NUM as f64) / (MAX_PREVIEW_DEN as f64)).max(1.0);
    let scale = (max_w / nw).min(max_h / nh).min(1.0);
    let width = (nw * scale).round().max(1.0) as u32;
    let height = (nh * scale).round().max(1.0) as u32;
    let desired_x = anchor_x - width as i32 / 2;
    let desired_y = anchor_y - height as i32 / 2;
    let max_x = work.x + work.width as i32 - width as i32;
    let max_y = work.y + work.height as i32 - height as i32;
    let x = desired_x.clamp(work.x, max_x.max(work.x));
    let y = desired_y.clamp(work.y, max_y.max(work.y));
    PinPlacement {
        x,
        y,
        width,
        height,
    }
}

/// 把选区请求的矩形（物理像素）转换为中心的预览贴图：选区通常就是原图尺寸，
/// 超大选区（例如整屏）会按 `fit_preview` 缩到工作区内。
pub fn fit_selection_pin(
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    natural_w: u32,
    natural_h: u32,
    work: WorkArea,
) -> PinPlacement {
    let anchor_x = x.saturating_add(width as i32 / 2);
    let anchor_y = y.saturating_add(height as i32 / 2);
    fit_preview(natural_w, natural_h, work, anchor_x, anchor_y)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK_4K: WorkArea = WorkArea {
        x: 0,
        y: 0,
        width: 3840,
        height: 2080,
    };

    #[test]
    fn small_image_stays_original_size_centered_on_anchor() {
        let p = fit_preview(400, 300, WORK_4K, 1000, 900);
        assert_eq!(p.width, 400);
        assert_eq!(p.height, 300);
        assert_eq!(p.x, 800);
        assert_eq!(p.y, 750);
    }

    #[test]
    fn large_image_is_capped_to_75_percent_of_work_area_keeping_aspect() {
        let p = fit_preview(3840, 2160, WORK_4K, 1920, 1040);
        // 高度受 2080 * 0.75 = 1560 限制；宽度按比例 2773（±1）。
        assert_eq!(p.height, 1560);
        assert!((p.width as i32 - 2773).abs() <= 1, "width={}", p.width);
        assert!(p.width as f64 / p.height as f64 - 16.0 / 9.0 < 0.01);
        assert!(p.x >= WORK_4K.x);
        assert!(p.y >= WORK_4K.y);
        assert!(p.x + p.width as i32 <= WORK_4K.x + WORK_4K.width as i32);
        assert!(p.y + p.height as i32 <= WORK_4K.y + WORK_4K.height as i32);
    }

    #[test]
    fn wide_image_is_capped_by_width() {
        let p = fit_preview(4000, 500, WORK_4K, 1920, 1040);
        assert_eq!(p.width, 2880);
        assert_eq!(p.height, 360);
    }

    #[test]
    fn portrait_image_is_capped_by_height() {
        let p = fit_preview(800, 3000, WORK_4K, 1920, 1040);
        assert_eq!(p.height, 1560);
        assert_eq!(p.width, 416);
    }

    #[test]
    fn anchor_near_edges_is_clamped_into_work_area() {
        let p = fit_preview(800, 600, WORK_4K, 10, 5);
        assert_eq!(p.x, 0);
        assert_eq!(p.y, 0);
        assert_eq!(p.width, 800);
        assert_eq!(p.height, 600);

        let p = fit_preview(800, 600, WORK_4K, 3835, 2075);
        assert_eq!(p.x + p.width as i32, WORK_4K.width as i32);
        assert_eq!(p.y + p.height as i32, WORK_4K.height as i32);
    }

    #[test]
    fn secondary_monitor_offsets_are_respected() {
        let work = WorkArea {
            x: -2560,
            y: 0,
            width: 2560,
            height: 1400,
        };
        let p = fit_preview(300, 200, work, -2500, 100);
        assert_eq!(p.width, 300);
        assert_eq!(p.height, 200);
        assert_eq!(p.x, work.x);
        assert_eq!(p.y, 0);
    }

    #[test]
    fn selection_pin_shrinks_large_selection_around_its_center() {
        let p = fit_selection_pin(0, 0, 3840, 2160, 3840, 2160, WORK_4K);
        assert_eq!(p.height, 1560);
        // 选区中心 (1920, 1080) 作为锚点，再夹取进工作区。
        let center_x = p.x + p.width as i32 / 2;
        let center_y = p.y + p.height as i32 / 2;
        assert!((center_x - 1920).abs() <= 1);
        assert!((center_y - 1080).abs() <= 1);
    }

    #[test]
    fn zero_dimensions_fall_back_to_one_pixel() {
        let p = fit_preview(0, 0, WORK_4K, 100, 100);
        assert_eq!(p.width, 1);
        assert_eq!(p.height, 1);
    }
}
