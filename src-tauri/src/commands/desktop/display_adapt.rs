//! 分辨率、DPI 与任务栏工作区变化时的可逆布局适配（纯函数，不读写磁盘、不移动窗口）。
use super::layout::clamp_rect;
use super::models::*;

pub fn rect_anchor(rect: &WidgetRect, bounds: &ScreenBounds) -> (f64, f64) {
    let travel_x = bounds.width.saturating_sub(rect.width) as f64;
    let travel_y = bounds.height.saturating_sub(rect.height) as f64;
    let ax = if travel_x > 0.0 {
        ((rect.x - bounds.x) as f64 / travel_x).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let ay = if travel_y > 0.0 {
        ((rect.y - bounds.y) as f64 / travel_y).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (ax, ay)
}

pub fn update_widget_anchor(widget: &mut DesktopWidget, bounds: &ScreenBounds) {
    let (ax, ay) = rect_anchor(&widget.rect(), bounds);
    widget.anchor_x = Some(ax);
    widget.anchor_y = Some(ay);
}

pub fn update_layout_context(layout: &mut DesktopLayout, bounds: &ScreenBounds, scale: f64) {
    layout.version = LAYOUT_VERSION;
    layout.work_area = Some(*bounds);
    layout.scale_factor = scale;
}

fn valid_scale(scale: f64) -> f64 {
    if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    }
}

fn clean_anchor(value: Option<f64>, fallback: f64) -> f64 {
    value
        .filter(|v| v.is_finite())
        .map(|v| v.clamp(0.0, 1.0))
        .unwrap_or_else(|| fallback.clamp(0.0, 1.0))
}

fn scale_dim(value: u32, from: f64, to: f64) -> u32 {
    ((value as f64 * to / from).round().max(1.0)) as u32
}

fn rects_overlap(a: &WidgetRect, b: &WidgetRect) -> bool {
    let a_right = i64::from(a.x) + i64::from(a.width);
    let b_right = i64::from(b.x) + i64::from(b.width);
    let a_bottom = i64::from(a.y) + i64::from(a.height);
    let b_bottom = i64::from(b.y) + i64::from(b.height);
    i64::from(a.x) < b_right
        && i64::from(b.x) < a_right
        && i64::from(a.y) < b_bottom
        && i64::from(b.y) < a_bottom
}

fn clamped_at(x: i32, y: i32, base: &WidgetRect, kind: &str, bounds: &ScreenBounds) -> WidgetRect {
    let mut rect = WidgetRect {
        x,
        y,
        width: base.width,
        height: base.height,
    };
    clamp_rect(&mut rect, kind, bounds);
    rect
}

/// 为「原本不重叠、适配后新重叠」的组件找最近的空位；找不到保持原位。
/// 只改 x/y，不改锚点，因此不会污染下一轮或大屏恢复时的参考位置。
fn resolve_new_overlaps(
    layout: &mut DesktopLayout,
    original: &[WidgetRect],
    source_bounds: &ScreenBounds,
    has_context: bool,
    bounds: &ScreenBounds,
) {
    // legacy 迁移时以夹取后的原位置判断是否原本重叠，避免把本来就在屏外的越界当成「主动叠放」。
    let mut before = Vec::with_capacity(original.len());
    for (i, rect) in original.iter().enumerate() {
        if has_context {
            before.push(*rect);
        } else {
            before.push(clamped_at(
                rect.x,
                rect.y,
                rect,
                &layout.widgets[i].kind,
                source_bounds,
            ));
        }
    }
    let n = layout.widgets.len();
    let mut originally_overlaps = vec![vec![false; n]; n];
    for i in 0..n {
        for j in 0..i {
            originally_overlaps[i][j] = rects_overlap(&before[i], &before[j]);
        }
    }

    let placed: Vec<WidgetRect> = layout.widgets.iter().map(|w| w.rect()).collect();
    let mut current = placed;

    for i in 0..n {
        let base = current[i];
        let conflicts = |rect: &WidgetRect, current: &[WidgetRect]| {
            (0..i)
                .filter(|&j| !originally_overlaps[i][j] && rects_overlap(&rect, &current[j]))
                .count()
        };
        if conflicts(&base, &current) == 0 {
            continue;
        }
        let limit_x = bounds
            .x
            .saturating_add(bounds.width.saturating_sub(base.width) as i32);
        let limit_y = bounds
            .y
            .saturating_add(bounds.height.saturating_sub(base.height) as i32);
        let mut candidates: Vec<(i32, i32)> = Vec::new();
        let mut x = bounds.x;
        loop {
            candidates.push((x, bounds.y));
            let mut y = bounds.y.saturating_add(24);
            while y <= limit_y {
                candidates.push((x, y));
                y = y.saturating_add(24);
            }
            candidates.push((x, limit_y));
            if x >= limit_x {
                break;
            }
            x = x.saturating_add(24).min(limit_x);
        }
        for item in &mut candidates {
            item.1 = item.1.clamp(bounds.y, limit_y);
        }
        candidates.sort_by_key(|&(cx, cy)| {
            let dx = i64::from(cx) - i64::from(base.x);
            let dy = i64::from(cy) - i64::from(base.y);
            dx * dx + dy * dy
        });
        candidates.dedup();
        for (cx, cy) in candidates {
            let candidate = clamped_at(cx, cy, &base, &layout.widgets[i].kind, bounds);
            if conflicts(&candidate, &current) == 0 {
                current[i] = candidate;
                layout.widgets[i].set_rect(candidate);
                break;
            }
        }
    }
}

/// 按当前主显示器工作区与缩放因子适配布局；锚点保持不变以保证分辨率往返可还原。
pub fn prepare_layout_for_bounds(
    layout: &mut DesktopLayout,
    bounds: &ScreenBounds,
    scale_factor: f64,
) -> bool {
    let scale = valid_scale(scale_factor);
    let before = layout.clone();
    let has_context = layout.work_area.is_some();
    let source_bounds = layout.work_area.unwrap_or(*bounds);
    let source_scale = if has_context {
        valid_scale(layout.scale_factor)
    } else {
        // v3 旧布局没有 scaleFactor：物理尺寸本来就是按当前屏幕记录的，首次迁移不做 DPI 放大。
        scale
    };

    let original: Vec<WidgetRect> = layout.widgets.iter().map(|w| w.rect()).collect();
    for widget in &mut layout.widgets {
        let (fallback_x, fallback_y) = rect_anchor(&widget.rect(), &source_bounds);
        let ax = clean_anchor(widget.anchor_x, fallback_x);
        let ay = clean_anchor(widget.anchor_y, fallback_y);
        widget.anchor_x = Some(ax);
        widget.anchor_y = Some(ay);

        let width = if has_context {
            scale_dim(widget.width, source_scale, scale)
        } else {
            widget.width
        };
        let height = if has_context {
            scale_dim(widget.height, source_scale, scale)
        } else {
            widget.height
        };
        let mut rect = WidgetRect {
            x: 0,
            y: 0,
            width,
            height,
        };
        clamp_rect(&mut rect, &widget.kind, bounds);
        let travel_x = bounds.width.saturating_sub(rect.width) as f64;
        let travel_y = bounds.height.saturating_sub(rect.height) as f64;
        rect.x = bounds.x.saturating_add((ax * travel_x).round() as i32);
        rect.y = bounds.y.saturating_add((ay * travel_y).round() as i32);
        clamp_rect(&mut rect, &widget.kind, bounds);
        widget.set_rect(rect);
    }

    resolve_new_overlaps(layout, &original, &source_bounds, has_context, bounds);
    update_layout_context(layout, bounds, scale);
    *layout != before
}
