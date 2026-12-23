//! 桌面组件布局持久化（`<data_dir>/desktop_widgets.json`）与主显示器范围夹取。
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use super::models::*;

/// 串行化布局文件的「读取-修改-写回」。
static LAYOUT_LOCK: Mutex<()> = Mutex::new(());
static ID_SEQ: AtomicU64 = AtomicU64::new(1);

pub fn lock_layout() -> std::sync::MutexGuard<'static, ()> {
    LAYOUT_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn layout_file_path() -> PathBuf {
    crate::commands::foundation::get_data_dir().join("desktop_widgets.json")
}

/// 读取布局；文件不存在返回默认布局，损坏时把原文件改名为 `.bad` 备份并回退默认布局。
pub fn load_layout_from(path: &Path) -> DesktopLayout {
    if !path.exists() {
        return DesktopLayout::default();
    }
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) => {
            crate::exit_log::exit_log(&format!("[desktop] 读取布局失败: {err}"));
            return DesktopLayout::default();
        }
    };
    match serde_json::from_slice::<DesktopLayout>(&bytes) {
        Ok(mut layout) => {
            normalize_layout(&mut layout);
            layout
        }
        Err(err) => {
            let backup = backup_path(path);
            if let Err(rename_err) = std::fs::rename(path, &backup) {
                crate::exit_log::exit_log(&format!(
                    "[desktop] 布局损坏且备份失败: {err}; {rename_err}"
                ));
            } else {
                crate::exit_log::exit_log(&format!(
                    "[desktop] 布局损坏，已备份到 {}: {err}",
                    backup.display()
                ));
            }
            DesktopLayout::default()
        }
    }
}

fn backup_path(path: &Path) -> PathBuf {
    let mut raw = path.as_os_str().to_os_string();
    raw.push(".bad");
    PathBuf::from(raw)
}

/// 写入布局：临时文件 + 重命名（同目录内原子替换）。
pub fn save_layout_to(path: &Path, layout: &DesktopLayout) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("创建布局目录失败: {e}"))?;
    }
    let bytes = serde_json::to_vec_pretty(layout).map_err(|e| format!("序列化布局失败: {e}"))?;
    let mut tmp_raw = path.as_os_str().to_os_string();
    tmp_raw.push(".tmp");
    let tmp = PathBuf::from(tmp_raw);
    std::fs::write(&tmp, &bytes).map_err(|e| format!("写入布局临时文件失败: {e}"))?;
    if let Err(err) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("替换布局文件失败: {err}"));
    }
    Ok(())
}

/// 清理无效条目：保留已知 kind、去重 id、保证 config 为对象。
pub fn normalize_layout(layout: &mut DesktopLayout) {
    // v3 起用 enabled 作为桌面组件功能总开关；旧布局无此字段，迁移为开启（系统桌面仅在确实有组件时隐藏）。
    if layout.version < 3 {
        layout.enabled = true;
    }
    layout.version = LAYOUT_VERSION;
    let mut seen = HashSet::new();
    layout.widgets.retain_mut(|widget| {
        if widget.id.trim().is_empty() || !is_valid_kind(&widget.kind) {
            return false;
        }
        if !seen.insert(widget.id.clone()) {
            return false;
        }
        if !widget.config.is_object() {
            widget.config = serde_json::json!({});
        }
        if widget.kind == KIND_MODULE_CARD {
            let Some(module_id) = widget.module_id.as_deref() else {
                return false;
            };
            if !crate::module_policy::MODULE_IDS.contains(&module_id) || module_id == "desktop" {
                return false;
            }
        }
        true
    });
}

/// 把单个组件的尺寸与位置夹取到主显示器工作区内。
pub fn clamp_rect(rect: &mut WidgetRect, kind: &str, bounds: &ScreenBounds) {
    let (min_w, min_h) = min_size(kind);
    let max_w = bounds.width.max(1);
    let max_h = bounds.height.max(1);
    let min_w = min_w.min(max_w);
    let min_h = min_h.min(max_h);
    rect.width = rect.width.clamp(min_w, max_w);
    rect.height = rect.height.clamp(min_h, max_h);
    let max_x = bounds
        .x
        .saturating_add(max_w.saturating_sub(rect.width) as i32);
    let max_y = bounds
        .y
        .saturating_add(max_h.saturating_sub(rect.height) as i32);
    rect.x = rect.x.clamp(bounds.x, max_x);
    rect.y = rect.y.clamp(bounds.y, max_y);
}

pub fn clamp_widget(widget: &mut DesktopWidget, bounds: &ScreenBounds) {
    let mut rect = widget.rect();
    clamp_rect(&mut rect, &widget.kind, bounds);
    widget.set_rect(rect);
}

pub fn clamp_layout(layout: &mut DesktopLayout, bounds: &ScreenBounds) {
    for widget in &mut layout.widgets {
        clamp_widget(widget, bounds);
    }
}

/// 初次添加组件时按 28px 阶梯错开放置，避免完全重叠。
pub fn staircase_position(existing: usize, bounds: &ScreenBounds) -> (i32, i32) {
    let slot = (existing % 10) as i32;
    let step = 28i32.saturating_mul(slot);
    (
        bounds.x.saturating_add(24).saturating_add(step),
        bounds.y.saturating_add(24).saturating_add(step),
    )
}

pub fn generate_widget_id(layout: &DesktopLayout) -> String {
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    loop {
        let seq = ID_SEQ.fetch_add(1, Ordering::Relaxed);
        let id = format!("w-{now_ms:x}{seq:x}");
        if layout.widgets.iter().all(|widget| widget.id != id) {
            return id;
        }
    }
}

/// 读取布局并夹取到给定工作区（不落盘）。
pub fn read_layout_clamped(bounds: &ScreenBounds) -> DesktopLayout {
    let mut layout = load_layout_from(&layout_file_path());
    clamp_layout(&mut layout, bounds);
    layout
}

/// 读取布局 + 持久化夹取结果，返回夹取后的布局（仅在有变化时写盘）。
pub fn load_and_persist_clamped(bounds: &ScreenBounds) -> DesktopLayout {
    let mut layout = load_layout_from(&layout_file_path());
    let mut before = layout.clone();
    normalize_layout(&mut before);
    normalize_layout(&mut layout);
    clamp_layout(&mut layout, bounds);
    if layout != before {
        if let Err(err) = save_layout_to(&layout_file_path(), &layout) {
            crate::exit_log::exit_log(&format!("[desktop] 保存夹取后的布局失败: {err}"));
        }
    }
    layout
}

/// 双击桌面空白时所有组件显隐的目标状态：功能关闭或没有组件时返回 None。
pub fn toggle_target_visible(layout: &DesktopLayout) -> Option<bool> {
    if !layout.enabled || layout.widgets.is_empty() {
        return None;
    }
    Some(!layout.widgets.iter().any(|widget| widget.visible))
}
