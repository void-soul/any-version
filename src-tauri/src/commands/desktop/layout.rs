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

/// 读取布局文件原始内容（**不做归一化**）。
///
/// - `Ok(None)`：文件不存在或读不出来（读失败已写日志）。
/// - `Err(())`：文件损坏（已备份为 `.bad`，调用方应回退默认布局）。
fn read_layout_file(path: &Path) -> Result<Option<DesktopLayout>, ()> {
    if !path.exists() {
        return Ok(None);
    }
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) => {
            crate::exit_log::exit_log(&format!("[desktop] 读取布局失败: {err}"));
            return Ok(None);
        }
    };
    match serde_json::from_slice::<DesktopLayout>(&bytes) {
        Ok(layout) => Ok(Some(layout)),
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
            Err(())
        }
    }
}

/// 读取布局；文件不存在返回默认布局，损坏时把原文件改名为 `.bad` 备份并回退默认布局。
pub fn load_layout_from(path: &Path) -> DesktopLayout {
    match read_layout_file(path) {
        Ok(Some(mut layout)) => {
            normalize_layout(&mut layout);
            layout
        }
        _ => DesktopLayout::default(),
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

/// 清理无效条目：保留已知 kind、同 kind 只保留最后一个、去重 id、保证 config 为对象。
///
/// **同 kind 只保留最后一个**（2026-12-23）：规则「每种组件只允许一个」是在
/// `desktop_add_widget` 里加的，但**存量布局**里可能有加规则之前添加的同 kind 组件。
/// 面板的「已添加」判断按 kind 走，于是这类布局会让该 kind 永远显示「已添加」、
/// 再也加不进去（用户侧表现：某个组件加不上、也没有任何提示）。
/// 保留**后出现**的那个（后来调整过的那个通常是用户真正在用的），丢弃更早的，
/// 并写一行日志便于追溯被清掉了哪些条目。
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
        true
    });
    dedupe_widget_kinds(layout);
}

/// 同 kind 只保留最后一个，其余丢弃（保留数组里的相对顺序）。
fn dedupe_widget_kinds(layout: &mut DesktopLayout) {
    let mut last_index: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for (index, widget) in layout.widgets.iter().enumerate() {
        last_index.insert(widget.kind.clone(), index);
    }
    let widgets = std::mem::take(&mut layout.widgets);
    let mut dropped: Vec<String> = Vec::new();
    for (index, widget) in widgets.into_iter().enumerate() {
        if last_index.get(&widget.kind) == Some(&index) {
            layout.widgets.push(widget);
        } else {
            dropped.push(format!("{}({})", widget.kind, widget.id));
        }
    }
    if !dropped.is_empty() {
        crate::exit_log::exit_log(&format!(
            "[desktop] 清理重复组件（同 kind 只保留最后一个）: {}",
            dropped.join(", ")
        ));
    }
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

/// 纯读取并按目标工作区/DPI 适配（绝不写盘，也不自带布局锁，调用方自行决定是否持锁）。
pub fn read_prepared_layout(bounds: &ScreenBounds, scale_factor: f64) -> DesktopLayout {
    read_prepared_layout_from(&layout_file_path(), bounds, scale_factor)
}

/// 纯读取并按目标工作区/DPI 适配（绝不写盘）。
pub fn read_prepared_layout_from(
    path: &Path,
    bounds: &ScreenBounds,
    scale_factor: f64,
) -> DesktopLayout {
    let mut layout = load_layout_from(path);
    super::display_adapt::prepare_layout_for_bounds(&mut layout, bounds, scale_factor);
    layout
}

/// 读取 + 适配并在有变化时持久化（内部获取布局锁，调用方不要再持 `lock_layout`）。
pub fn load_and_persist_prepared(bounds: &ScreenBounds, scale_factor: f64) -> DesktopLayout {
    let _guard = lock_layout();
    load_and_persist_prepared_from(&layout_file_path(), bounds, scale_factor)
}

/// 读取 + 适配，仅在归一化或适配产生变化时原子写回（不自带锁，调用方负责并发串行化）。
pub fn load_and_persist_prepared_from(
    path: &Path,
    bounds: &ScreenBounds,
    scale_factor: f64,
) -> DesktopLayout {
    let raw = match read_layout_file(path) {
        Ok(Some(raw)) => raw,
        _ => return DesktopLayout::default(),
    };
    let mut layout = raw.clone();
    normalize_layout(&mut layout);
    super::display_adapt::prepare_layout_for_bounds(&mut layout, bounds, scale_factor);
    if layout != raw {
        if let Err(err) = save_layout_to(path, &layout) {
            crate::exit_log::exit_log(&format!("[desktop] 保存适配后的布局失败: {err}"));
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
