//! 分辨率/DPI 自适应布局与只读不落盘的回归测试。
use std::sync::atomic::{AtomicU64, Ordering};

use super::display_adapt::*;
use super::layout::{
    load_and_persist_prepared_from, load_layout_from, normalize_layout, read_prepared_layout_from,
    save_layout_to,
};
use super::models::*;

static SEQ: AtomicU64 = AtomicU64::new(1);

fn bounds(x: i32, y: i32, width: u32, height: u32) -> ScreenBounds {
    ScreenBounds {
        x,
        y,
        width,
        height,
    }
}

fn widget(id: &str, kind: &str, x: i32, y: i32, width: u32, height: u32) -> DesktopWidget {
    DesktopWidget {
        id: id.to_string(),
        kind: kind.to_string(),
        x,
        y,
        width,
        height,
        visible: true,
        locked: false,
        config: serde_json::json!({}),
        anchor_x: None,
        anchor_y: None,
    }
}

fn rects_overlap(a: &WidgetRect, b: &WidgetRect) -> bool {
    a.x < b.x.saturating_add(b.width as i32)
        && b.x < a.x.saturating_add(a.width as i32)
        && a.y < b.y.saturating_add(b.height as i32)
        && b.y < a.y.saturating_add(a.height as i32)
}

fn assert_in_bounds(widget: &DesktopWidget, area: &ScreenBounds) {
    let r = widget.rect();
    assert!(r.x >= area.x, "{widget:?} left out of {area:?}");
    assert!(r.y >= area.y, "{widget:?} top out of {area:?}");
    assert!(r.x + r.width as i32 <= area.x + area.width as i32);
    assert!(r.y + r.height as i32 <= area.y + area.height as i32);
}

#[test]
fn v3_json_defaults_and_migration_preserve_layout_without_initial_jump() {
    let raw = serde_json::json!({
        "version": 3,
        "enabled": true,
        "widgets": [
            {"id": "w1", "kind": "music", "x": 1500, "y": 700, "width": 340, "height": 148}
        ]
    });
    let mut layout: DesktopLayout = serde_json::from_value(raw).expect("deserialize v3");
    assert_eq!(layout.widgets[0].anchor_x, None);
    assert_eq!(layout.work_area, None);
    assert_eq!(layout.scale_factor, 1.0);
    normalize_layout(&mut layout);
    assert_eq!(layout.version, 4);

    let area = bounds(0, 0, 1920, 1040);
    prepare_layout_for_bounds(&mut layout, &area, 1.5);
    let w = &layout.widgets[0];
    assert_eq!((w.x, w.y, w.width, w.height), (1500, 700, 340, 148));
    assert!(w.anchor_x.is_some() && w.anchor_y.is_some());
    assert_eq!(layout.work_area, Some(area));
    assert_eq!(layout.scale_factor, 1.5);
}

#[test]
fn large_small_large_roundtrip_restores_positions_and_anchors() {
    let large = bounds(0, 0, 2560, 1400);
    let small = bounds(0, 0, 1366, 728);
    let mut layout = DesktopLayout {
        work_area: Some(large),
        ..DesktopLayout::default()
    };
    layout.widgets = vec![
        widget("w1", KIND_MUSIC, 50, 60, 340, 240),
        widget("w2", KIND_TASKS, 1200, 500, 320, 340),
        widget("w3", KIND_FAVORITES, 2196, 1060, 340, 300),
    ];
    for w in &mut layout.widgets {
        update_widget_anchor(w, &large);
    }
    let original_rects: Vec<WidgetRect> = layout.widgets.iter().map(|w| w.rect()).collect();
    let original_anchors: Vec<(Option<f64>, Option<f64>)> = layout
        .widgets
        .iter()
        .map(|w| (w.anchor_x, w.anchor_y))
        .collect();

    assert!(prepare_layout_for_bounds(&mut layout, &small, 1.0));
    for w in &layout.widgets {
        assert_in_bounds(w, &small);
    }
    for i in 0..layout.widgets.len() {
        for j in (i + 1)..layout.widgets.len() {
            assert!(!rects_overlap(
                &layout.widgets[i].rect(),
                &layout.widgets[j].rect()
            ));
        }
    }

    assert!(prepare_layout_for_bounds(&mut layout, &large, 1.0));
    for (i, w) in layout.widgets.iter().enumerate() {
        assert_eq!(w.rect(), original_rects[i], "position {i} must roundtrip");
        assert_eq!((w.anchor_x, w.anchor_y), original_anchors[i]);
    }
    assert!(!prepare_layout_for_bounds(&mut layout, &large, 1.0));
}

#[test]
fn bottom_right_widget_stays_flush_after_work_area_shrinks() {
    let old_area = bounds(0, 0, 1920, 1080);
    let new_area = bounds(0, 0, 1280, 640); // 分辨率变窄 + 任务栏占高
    let mut layout = DesktopLayout {
        work_area: Some(old_area),
        ..DesktopLayout::default()
    };
    let mut w = widget("w1", KIND_MUSIC, 1920 - 340, 1080 - 148, 340, 148);
    update_widget_anchor(&mut w, &old_area);
    assert_eq!(w.anchor_x, Some(1.0));
    assert_eq!(w.anchor_y, Some(1.0));
    layout.widgets.push(w);

    prepare_layout_for_bounds(&mut layout, &new_area, 1.0);
    let w = &layout.widgets[0];
    assert_eq!(w.x, 1280 - 340);
    assert_eq!(w.y, 640 - 148);
    assert_eq!(w.anchor_x, Some(1.0));
    assert_eq!(w.anchor_y, Some(1.0));
}

#[test]
fn dpi_change_scales_size_by_ratio_and_keeps_zero_anchor_position() {
    let area = bounds(0, 0, 1920, 1040);
    let mut layout = DesktopLayout {
        work_area: Some(area),
        scale_factor: 1.0,
        ..DesktopLayout::default()
    };
    let mut w = widget("w1", KIND_MUSIC, 0, 0, 320, 200);
    update_widget_anchor(&mut w, &area);
    layout.widgets.push(w);

    prepare_layout_for_bounds(&mut layout, &area, 1.5);
    let w = &layout.widgets[0];
    assert_eq!((w.width, w.height), (480, 300));
    assert_eq!((w.x, w.y), (0, 0));
    assert_eq!(layout.scale_factor, 1.5);

    prepare_layout_for_bounds(&mut layout, &area, 1.0);
    let w = &layout.widgets[0];
    assert_eq!((w.width, w.height), (320, 200));
    assert_eq!((w.x, w.y), (0, 0));
}

#[test]
fn new_overlaps_are_offset_while_user_stacked_pairs_are_preserved() {
    let old_area = bounds(0, 0, 1920, 1040);
    let small = bounds(0, 0, 1280, 720);
    let mut layout = DesktopLayout {
        work_area: Some(old_area),
        ..DesktopLayout::default()
    };
    // A/B 原本不重叠（右边缘 1440 < 1450），缩到 1280 宽后按锚点计算会重叠。
    let mut a = widget("a", KIND_MUSIC, 1100, 0, 340, 148);
    let mut b = widget("b", KIND_FAVORITES, 1450, 0, 340, 300);
    // C/D 是用户主动叠放的，适配后不应被强行拆开。
    let mut c = widget("c", KIND_TASKS, 40, 400, 320, 340);
    let mut d = widget("d", KIND_NEWS, 80, 440, 360, 320);
    for w in [&mut a, &mut b, &mut c, &mut d] {
        update_widget_anchor(w, &old_area);
    }
    layout.widgets = vec![a, b, c, d];

    prepare_layout_for_bounds(&mut layout, &small, 1.0);
    for w in &layout.widgets {
        assert_in_bounds(w, &small);
    }
    assert!(
        !rects_overlap(&layout.widgets[0].rect(), &layout.widgets[1].rect()),
        "newly overlapping pair must be separated: {:?} vs {:?}",
        layout.widgets[0].rect(),
        layout.widgets[1].rect()
    );
    assert!(
        rects_overlap(&layout.widgets[2].rect(), &layout.widgets[3].rect()),
        "intentionally stacked pair must stay stacked"
    );
    // 自动适配不能把避让偏移写进锚点，否则下次变化会累积漂移。
    assert!(layout.widgets[1].anchor_x.is_some());
    let anchor_b = layout.widgets[1].anchor_x.unwrap();
    let expected_travel = (small.width - layout.widgets[1].width) as f64;
    let expected_x = (anchor_b * expected_travel).round() as i32;
    assert_ne!(layout.widgets[1].x, expected_x);
}

#[test]
fn pure_read_preparation_never_writes_disk_but_persist_variant_saves_context() {
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("kira-desktop-adapt-{}-{seq}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let path = dir.join("desktop_widgets.json");
    let old_area = bounds(0, 0, 2560, 1400);
    let mut layout = DesktopLayout {
        work_area: Some(old_area),
        ..DesktopLayout::default()
    };
    let mut w = widget("w1", KIND_MUSIC, 2220, 1252, 340, 148);
    update_widget_anchor(&mut w, &old_area);
    layout.widgets.push(w);
    save_layout_to(&path, &layout).expect("save layout");
    let before = std::fs::read(&path).expect("read before");

    let small = bounds(0, 0, 1280, 720);
    let prepared = read_prepared_layout_from(&path, &small, 1.25);
    assert_in_bounds(&prepared.widgets[0], &small);
    assert_eq!(std::fs::read(&path).expect("read after"), before);

    let persisted = load_and_persist_prepared_from(&path, &small, 1.25);
    assert_eq!(persisted, prepared);
    let on_disk = load_layout_from(&path);
    assert_eq!(on_disk, prepared);
    assert_eq!(on_disk.widgets[0].anchor_x, prepared.widgets[0].anchor_x);
    let _ = std::fs::remove_dir_all(&dir);
}
