//! 桌面模块纯逻辑单测：布局持久化/夹取/规范化、桌面项枚举排序过滤、图标缓存失效、窗口标签。
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use super::icons::icon_for_path_with;
use super::items::{classify_kind, collect_from_dirs, is_ignored_name};
use super::layout::*;
use super::models::*;
use super::native_icons::should_hide_native_icons;
use super::windows::{
    is_main_thread, is_widget_label, mark_main_thread, widget_id_from_label, widget_label,
};

static TEMP_SEQ: AtomicU64 = AtomicU64::new(1);

#[test]
fn main_thread_marker_only_matches_marked_thread() {
    mark_main_thread();
    assert!(is_main_thread());
    let other = std::thread::spawn(is_main_thread)
        .join()
        .expect("join worker thread");
    assert!(!other);
}

fn temp_dir(tag: &str) -> PathBuf {
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!(
        "kira-desktop-{tag}-{}-{nanos}-{seq}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn sample_widget(id: &str, kind: &str) -> DesktopWidget {
    let (width, height) = default_size(kind);
    DesktopWidget {
        id: id.to_string(),
        kind: kind.to_string(),
        x: 100,
        y: 100,
        width,
        height,
        visible: true,
        locked: false,
        config: serde_json::json!({}),
        anchor_x: None,
        anchor_y: None,
    }
}

#[test]
fn layout_roundtrip_and_missing_default() {
    let dir = temp_dir("roundtrip");
    let path = dir.join("desktop_widgets.json");
    assert!(DesktopLayout::default().enabled);
    assert_eq!(load_layout_from(&path), DesktopLayout::default());

    let mut layout = DesktopLayout::default();
    layout.enabled = false;
    let mut widget = sample_widget("w-1", KIND_TASKS);
    widget.locked = true;
    widget.config = serde_json::json!({"groups": [{"id": "g1", "name": "常用"}]});
    layout.widgets.push(widget);

    save_layout_to(&path, &layout).expect("save layout");
    let loaded = load_layout_from(&path);
    assert_eq!(loaded, layout);
    assert!(!dir.join("desktop_widgets.json.tmp").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn normalize_migrates_legacy_layout_to_feature_enabled() {
    let dir = temp_dir("migrate");
    let path = dir.join("desktop_widgets.json");
    let raw = serde_json::json!({"version": 2, "hideNativeIcons": false, "widgets": []});
    std::fs::write(
        &path,
        serde_json::to_vec(&raw).expect("serialize legacy layout"),
    )
    .expect("write legacy layout");
    let loaded = load_layout_from(&path);
    assert_eq!(loaded.version, LAYOUT_VERSION);
    assert!(loaded.enabled);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn native_icons_hidden_while_feature_enabled_with_widgets() {
    let mut layout = DesktopLayout::default();
    assert!(!should_hide_native_icons(&layout));
    let widget = sample_widget("w-1", KIND_DESKTOP_CONTAINER);
    layout.widgets.push(widget);
    assert!(should_hide_native_icons(&layout));
    layout.widgets[0].visible = false;
    assert!(should_hide_native_icons(&layout));
    layout.enabled = false;
    assert!(!should_hide_native_icons(&layout));
}

#[test]
fn native_icons_stay_visible_when_shown_together_with_widgets() {
    let mut layout = DesktopLayout::default();
    layout.widgets.push(sample_widget("w-1", KIND_MUSIC));
    layout.show_native_icons = true;
    assert!(!should_hide_native_icons(&layout));

    // 设置随布局落盘；升级前的布局没有该字段，保持「只显示组件」的旧行为。
    let json = serde_json::to_value(&layout).expect("serialize layout");
    assert_eq!(json["showNativeIcons"], true);
    let legacy: DesktopLayout =
        serde_json::from_str(r#"{"version":3,"enabled":true,"widgets":[]}"#).expect("legacy");
    assert!(!legacy.show_native_icons);
}

#[test]
fn toggle_target_visible_requires_enabled_widgets() {
    let mut layout = DesktopLayout::default();
    assert_eq!(toggle_target_visible(&layout), None);
    layout
        .widgets
        .push(sample_widget("w-1", KIND_DESKTOP_CONTAINER));
    assert_eq!(toggle_target_visible(&layout), Some(false));
    layout.widgets[0].visible = false;
    assert_eq!(toggle_target_visible(&layout), Some(true));
    layout.enabled = false;
    assert_eq!(toggle_target_visible(&layout), None);
}

#[test]
fn corrupt_layout_falls_back_and_keeps_bad_backup() {
    let dir = temp_dir("corrupt");
    let path = dir.join("desktop_widgets.json");
    std::fs::write(&path, b"{not json").expect("write corrupt layout");
    let loaded = load_layout_from(&path);
    assert_eq!(loaded, DesktopLayout::default());
    assert!(!path.exists());
    assert!(dir.join("desktop_widgets.json.bad").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn normalize_drops_invalid_and_duplicate_widgets() {
    let mut layout = DesktopLayout {
        version: 0,
        enabled: true,
        show_native_icons: false,
        work_area: None,
        scale_factor: 1.0,
        widgets: vec![
            sample_widget("w-1", KIND_MUSIC),
            sample_widget("w-1", KIND_TASKS),
            sample_widget("w-2", "unknown-kind"),
            DesktopWidget {
                config: serde_json::json!("oops"),
                ..sample_widget("w-4", KIND_TASKS)
            },
            // 通用模块卡已移除：旧布局里的 module-card 视为未知类型丢弃
            sample_widget("w-5", "module-card"),
        ],
    };
    normalize_layout(&mut layout);
    assert_eq!(layout.version, LAYOUT_VERSION);
    let ids: Vec<&str> = layout.widgets.iter().map(|w| w.id.as_str()).collect();
    assert_eq!(ids, vec!["w-1", "w-4"]);
    assert_eq!(layout.widgets[0].kind, KIND_MUSIC);
    assert_eq!(layout.widgets[1].kind, KIND_TASKS);
    assert!(layout.widgets[1].config.is_object());
}

#[test]
fn same_widget_detection_is_unique_per_kind() {
    let layout = DesktopLayout {
        version: LAYOUT_VERSION,
        enabled: true,
        show_native_icons: false,
        work_area: None,
        scale_factor: 1.0,
        widgets: vec![sample_widget("w-1", KIND_MUSIC)],
    };
    assert!(has_same_widget(&layout, KIND_MUSIC));
    assert!(!has_same_widget(&layout, KIND_TASKS));
}

#[test]
fn clamp_rect_respects_min_size_and_bounds() {
    let bounds = ScreenBounds {
        x: 0,
        y: 0,
        width: 1920,
        height: 1040,
    };
    // 过小 + 越界到左上外
    let mut rect = WidgetRect {
        x: -300,
        y: -50,
        width: 20,
        height: 10,
    };
    clamp_rect(&mut rect, KIND_TASKS, &bounds);
    assert_eq!(rect.x, 0);
    assert_eq!(rect.y, 0);
    assert_eq!((rect.width, rect.height), min_size(KIND_TASKS));

    // 越界到右下外
    let mut rect = WidgetRect {
        x: 5000,
        y: 5000,
        width: 300,
        height: 200,
    };
    clamp_rect(&mut rect, KIND_TASKS, &bounds);
    assert_eq!(rect.x, 1920 - 300);
    assert_eq!(rect.y, 1040 - 200);

    // 超过屏幕尺寸
    let mut rect = WidgetRect {
        x: 10,
        y: 10,
        width: 9999,
        height: 9999,
    };
    clamp_rect(&mut rect, KIND_DESKTOP_CONTAINER, &bounds);
    assert_eq!((rect.x, rect.y), (0, 0));
    assert_eq!((rect.width, rect.height), (1920, 1040));

    // 负坐标工作区（副屏在主屏左侧的场景仅作函数边界校验）
    let shifted = ScreenBounds {
        x: -1920,
        y: 40,
        width: 1920,
        height: 1000,
    };
    let mut rect = WidgetRect {
        x: -5000,
        y: 0,
        width: 300,
        height: 200,
    };
    clamp_rect(&mut rect, KIND_MUSIC, &shifted);
    assert_eq!(rect.x, -1920);
    assert_eq!(rect.y, 40);
}

#[test]
fn staircase_positions_and_generated_ids_are_unique() {
    let bounds = ScreenBounds {
        x: 10,
        y: 20,
        width: 1000,
        height: 800,
    };
    assert_eq!(staircase_position(0, &bounds), (34, 44));
    assert_eq!(staircase_position(1, &bounds), (62, 72));

    let mut layout = DesktopLayout::default();
    let first = generate_widget_id(&layout);
    layout.widgets.push(sample_widget(&first, KIND_MUSIC));
    let second = generate_widget_id(&layout);
    assert_ne!(first, second);
}

#[test]
fn widget_labels_roundtrip() {
    let label = widget_label("w-abc");
    assert_eq!(label, "desktop-widget-w-abc");
    assert!(is_widget_label(&label));
    assert!(!is_widget_label("main"));
    assert_eq!(widget_id_from_label(&label), Some("w-abc"));
    assert_eq!(widget_id_from_label("desktop-widget-"), None);
}

#[test]
fn kind_metadata_is_complete() {
    for kind in WIDGET_KINDS {
        assert!(is_valid_kind(kind));
        let (dw, dh) = default_size(kind);
        let (mw, mh) = min_size(kind);
        assert!(
            mw <= dw && mh <= dh,
            "min size must fit default size for {kind}"
        );
    }
    assert!(!is_valid_kind("unknown"));
    assert!(!is_valid_kind("module-card"));
    assert_eq!(module_of_kind("module-card"), None);
    assert_eq!(module_of_kind(KIND_MUSIC), Some("music"));
    assert_eq!(module_of_kind(KIND_BUDDY_CREDIT), Some("buddy"));
    assert_eq!(module_of_kind(KIND_BUDDY_2API), Some("buddy"));
    assert_eq!(module_of_kind(KIND_PICKY), Some("picky"));
    assert_eq!(module_of_kind(KIND_MIHOMO), Some("mihomo"));
    assert_eq!(module_of_kind(KIND_CLIPBOARD), Some("clipboard"));
    assert_eq!(module_of_kind(KIND_OTP), Some("otp"));
    assert_eq!(module_of_kind(KIND_SCREENSHOT), Some("screenshot"));
    assert_eq!(module_of_kind(KIND_LAUNCHER), Some("launcher"));
    assert_eq!(module_of_kind(KIND_RDP), Some("rdp"));
    assert_eq!(module_of_kind(KIND_CERT), Some("cert"));
    assert_eq!(module_of_kind(KIND_NETWORK), Some("network"));
    assert_eq!(module_of_kind(KIND_HTTP_SERVER), Some("httpServer"));
    assert_eq!(module_of_kind(KIND_RTSP_SERVER), Some("rtspServer"));
    assert_eq!(module_of_kind(KIND_SERVICE), Some("node"));
    assert_eq!(module_of_kind(KIND_API_HISTORY), Some("api"));
    assert_eq!(module_of_kind(KIND_AI_USAGE), Some("ai"));
    assert_eq!(module_of_kind(KIND_NEWS), Some("news"));
    assert_eq!(module_of_kind(KIND_DESKTOP_CONTAINER), None);
}

#[test]
fn desktop_items_are_filtered_and_sorted() {
    assert!(is_ignored_name("desktop.ini"));
    assert!(is_ignored_name("Desktop.INI"));
    assert!(!is_ignored_name("notes.txt"));

    let dir = temp_dir("items");
    std::fs::create_dir(dir.join("Projects")).expect("mkdir");
    std::fs::write(dir.join("zeta.txt"), b"hello").expect("write file");
    std::fs::write(dir.join("alpha.lnk"), b"fake").expect("write lnk");
    std::fs::write(dir.join("desktop.ini"), b"[.ShellClassInfo]").expect("write desktop.ini");
    let hidden = dir.join("secret.txt");
    std::fs::write(&hidden, b"hidden").expect("write hidden");
    #[cfg(windows)]
    {
        use windows_sys::Win32::Storage::FileSystem::{SetFileAttributesW, FILE_ATTRIBUTE_HIDDEN};
        let wide: Vec<u16> = hidden
            .to_string_lossy()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let ok = unsafe { SetFileAttributesW(wide.as_ptr(), FILE_ATTRIBUTE_HIDDEN) };
        assert_ne!(ok, 0, "set hidden attribute");
    }

    let items = collect_from_dirs(&[(dir.clone(), "user")]);
    let names: Vec<&str> = items.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(names, vec!["Projects", "alpha.lnk", "zeta.txt"]);
    assert_eq!(items[0].kind, "folder");
    assert_eq!(items[0].size, 0);
    assert_eq!(items[1].kind, "shortcut");
    assert_eq!(items[2].kind, "file");
    assert_eq!(items[2].size, 5);
    assert_eq!(items[0].source, "user");
    assert!(items[0].modified_ms > 0);
    assert!(!names.contains(&"desktop.ini"));
    assert!(!names.contains(&"secret.txt"));

    assert_eq!(classify_kind(&dir.join("x.url"), false), "shortcut");
    assert_eq!(classify_kind(&dir.join("x.exe"), false), "file");
    assert_eq!(classify_kind(&dir, true), "folder");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn icon_cache_reuses_same_mtime_and_invalidates_on_change() {
    let path = format!(
        "Z:\\kira-desktop-test-icon-{}-{}.lnk",
        std::process::id(),
        TEMP_SEQ.fetch_add(1, Ordering::Relaxed)
    );
    let mut calls = 0usize;
    let first = icon_for_path_with(&path, 100, || {
        calls += 1;
        Some("icon-a".to_string())
    });
    assert_eq!(first.as_deref(), Some("icon-a"));
    assert_eq!(calls, 1);

    let hit = icon_for_path_with(&path, 100, || {
        calls += 1;
        Some("should-not-run".to_string())
    });
    assert_eq!(hit.as_deref(), Some("icon-a"));
    assert_eq!(calls, 1);

    let changed = icon_for_path_with(&path, 200, || {
        calls += 1;
        Some("icon-b".to_string())
    });
    assert_eq!(changed.as_deref(), Some("icon-b"));
    assert_eq!(calls, 2);

    // 大小写不同的路径命中同一条缓存
    let upper = path.to_uppercase();
    let cached = icon_for_path_with(&upper, 200, || {
        calls += 1;
        None
    });
    assert_eq!(cached.as_deref(), Some("icon-b"));
    assert_eq!(calls, 2);
}

#[test]
fn normalize_keeps_only_the_last_widget_of_each_kind() {
    // 存量布局里可能有加「每 kind 唯一」规则之前添加的同 kind 组件：
    // 面板按 kind 判「已添加」，这类布局会让该 kind 永远加不进去。
    let mut layout = DesktopLayout {
        version: LAYOUT_VERSION,
        enabled: true,
        show_native_icons: false,
        work_area: None,
        scale_factor: 1.0,
        widgets: vec![
            sample_widget("w-old", KIND_BUDDY_CREDIT),
            sample_widget("w-music", KIND_MUSIC),
            sample_widget("w-new", KIND_BUDDY_CREDIT),
        ],
    };
    normalize_layout(&mut layout);
    let ids: Vec<&str> = layout.widgets.iter().map(|w| w.id.as_str()).collect();
    assert_eq!(ids, vec!["w-music", "w-new"], "同 kind 只保留最后一个");
    assert!(!layout.widgets.iter().any(|w| w.id == "w-old"));
}

#[test]
fn normalize_does_not_drop_widgets_of_distinct_kinds() {
    let mut layout = DesktopLayout {
        version: LAYOUT_VERSION,
        enabled: true,
        show_native_icons: false,
        work_area: None,
        scale_factor: 1.0,
        widgets: vec![
            sample_widget("w-1", KIND_MUSIC),
            sample_widget("w-2", KIND_TASKS),
            sample_widget("w-3", KIND_FAVORITES),
        ],
    };
    normalize_layout(&mut layout);
    assert_eq!(layout.widgets.len(), 3);
}

#[test]
fn load_and_persist_writes_back_deduplicated_layout() {
    // 同 kind 重复的脏数据必须被写回磁盘，否则每次启动都要重新清理一遍。
    let dir = temp_dir("dedupe-persist");
    let path = dir.join("desktop_widgets.json");
    let layout = DesktopLayout {
        version: LAYOUT_VERSION,
        enabled: true,
        show_native_icons: false,
        work_area: None,
        scale_factor: 1.0,
        widgets: vec![
            sample_widget("w-old", KIND_BUDDY_CREDIT),
            sample_widget("w-new", KIND_BUDDY_CREDIT),
        ],
    };
    save_layout_to(&path, &layout).expect("save layout");

    let bounds = ScreenBounds {
        x: 0,
        y: 0,
        width: 1920,
        height: 1040,
    };
    let loaded = load_and_persist_prepared_from(&path, &bounds, 1.0);
    let ids: Vec<&str> = loaded.widgets.iter().map(|w| w.id.as_str()).collect();
    assert_eq!(ids, vec!["w-new"]);

    // 磁盘上的文件也已经被清理过：再读一次不会再产生变化。
    let reread = load_layout_from(&path);
    let reread_ids: Vec<&str> = reread.widgets.iter().map(|w| w.id.as_str()).collect();
    assert_eq!(reread_ids, vec!["w-new"]);
    let _ = std::fs::remove_dir_all(&dir);
}
