//! 桌面模块命令实现：布局读写、组件增删改与窗口协同、模块跳转。
use tauri::{AppHandle, Emitter, Manager};

use super::display_adapt::{prepare_layout_for_bounds, update_widget_anchor};
use super::layout::*;
use super::models::*;
use super::native_icons;
use super::runtime;
use super::windows;

fn emit_layout(app: &AppHandle, layout: &DesktopLayout) {
    if let Err(err) = app.emit("desktop-layout-updated", layout) {
        crate::exit_log::exit_log(&format!("[desktop] 广播布局变更失败: {err}"));
    }
}

/// 组件窗口创建失败明细事件（payload：`{ count, errors }`）。
///
/// 「全部显示」时可能只有个别组件窗口创建失败（WebView 资源、父子窗口挂接等）。
/// 旧行为是把所有失败拼成一条错误整体抛回，前端统一弹「保存失败」——
/// 用户看到的是「全都没开成」，实际却有十几个组件已经打开了（2026-12-23 反馈）。
/// 现在改为：**已生效的照常返回**，失败明细单独广播，由前端提示具体原因。
pub const DESKTOP_WIDGET_ERRORS_EVENT: &str = "desktop-widget-errors";

/// 双击桌面空白把全部组件隐藏时广播（前端据此提示恢复入口）。
pub const DESKTOP_WIDGETS_HIDDEN_EVENT: &str = "desktop-widgets-hidden";

/// 广播组件窗口失败明细（失败不阻断其余组件）。
fn emit_widget_errors(app: &AppHandle, errors: &[String]) {
    if errors.is_empty() {
        return;
    }
    crate::exit_log::exit_log(&format!(
        "[desktop] 有 {} 个组件窗口创建失败: {}",
        errors.len(),
        errors.join("；")
    ));
    let payload = serde_json::json!({ "count": errors.len(), "errors": errors });
    let _ = app.emit(DESKTOP_WIDGET_ERRORS_EVENT, payload);
}

/// 在布局锁内读取 → 按当前显示环境适配 → 修改 → 落盘。
/// 先适配再修改，保证未编辑的组件也按当前屏幕与锚点保存，不会顺带写回旧的越界夹取值。
fn mutate_and_save<R>(
    app: &AppHandle,
    f: impl FnOnce(&mut DesktopLayout, &ScreenBounds) -> Result<R, String>,
) -> Result<(DesktopLayout, R), String> {
    let bounds = windows::primary_bounds(app);
    let scale = windows::primary_scale_factor(app);
    let _guard = lock_layout();
    let mut layout = load_layout_from(&layout_file_path());
    prepare_layout_for_bounds(&mut layout, &bounds, scale);
    let out = f(&mut layout, &bounds)?;
    normalize_layout(&mut layout);
    layout.work_area = Some(bounds);
    layout.scale_factor = scale;
    save_layout_to(&layout_file_path(), &layout)?;
    Ok((layout, out))
}

#[tauri::command]
pub fn desktop_get_layout(app: AppHandle) -> Result<DesktopLayout, String> {
    let bounds = windows::primary_bounds(&app);
    let scale = windows::primary_scale_factor(&app);
    let _guard = lock_layout();
    Ok(read_prepared_layout(&bounds, scale))
}

/// 主显示器工作区（物理像素）：前端拖动组件时用于吸附到屏幕边缘/中线。
#[tauri::command]
pub fn desktop_get_screen_bounds(app: AppHandle) -> ScreenBounds {
    windows::primary_bounds(&app)
}

#[tauri::command]
pub async fn desktop_add_widget(app: AppHandle, kind: String) -> Result<DesktopLayout, String> {
    if !is_valid_kind(&kind) {
        return Err(format!("未知组件类型：{kind}"));
    }
    let (layout, widget) = mutate_and_save(&app, |layout, bounds| {
        if !layout.enabled {
            return Err("桌面组件功能已关闭".into());
        }
        if has_same_widget(layout, &kind) {
            return Err("该组件已添加，无需重复添加".into());
        }
        let id = generate_widget_id(layout);
        let (width, height) = default_size(&kind);
        let (x, y) = staircase_position(layout.widgets.len(), bounds);
        let mut widget = DesktopWidget {
            id,
            kind: kind.clone(),
            x,
            y,
            width,
            height,
            visible: true,
            locked: false,
            config: serde_json::json!({}),
            anchor_x: None,
            anchor_y: None,
        };
        clamp_widget(&mut widget, bounds);
        update_widget_anchor(&mut widget, bounds);
        layout.widgets.push(widget.clone());
        Ok(widget)
    })?;
    if let Err(err) = windows::create_widget_window(&app, &widget) {
        // 窗口创建失败时回滚布局，避免留下不可见条目
        if let Ok((rolled_back, _)) = mutate_and_save(&app, |layout, _| {
            layout.widgets.retain(|w| w.id != widget.id);
            Ok(())
        }) {
            emit_layout(&app, &rolled_back);
        }
        return Err(err);
    }
    native_icons::apply_for_layout(&layout);
    runtime::sync(&app, &layout);
    emit_layout(&app, &layout);
    Ok(layout)
}

#[tauri::command]
pub async fn desktop_remove_widget(app: AppHandle, id: String) -> Result<DesktopLayout, String> {
    let (layout, ()) = mutate_and_save(&app, |layout, _| {
        let before = layout.widgets.len();
        layout.widgets.retain(|w| w.id != id);
        if layout.widgets.len() == before {
            return Err("组件不存在".into());
        }
        Ok(())
    })?;
    emit_layout(&app, &layout);
    windows::destroy_widget_window(&app, &id);
    native_icons::apply_for_layout(&layout);
    runtime::sync(&app, &layout);
    Ok(layout)
}

#[tauri::command]
pub async fn desktop_update_widget_rect(
    app: AppHandle,
    id: String,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
) -> Result<DesktopLayout, String> {
    let requested = WidgetRect {
        x,
        y,
        width,
        height,
    };
    let (layout, widget) = mutate_and_save(&app, |layout, bounds| {
        let widget = layout
            .widgets
            .iter_mut()
            .find(|w| w.id == id)
            .ok_or_else(|| "组件不存在".to_string())?;
        let mut rect = requested;
        clamp_rect(&mut rect, &widget.kind, bounds);
        widget.set_rect(rect);
        update_widget_anchor(widget, bounds);
        Ok(widget.clone())
    })?;
    if let Err(err) = windows::sync_widget_rect(&app, &widget) {
        crate::exit_log::exit_log(&format!("[desktop] 同步组件尺寸位置失败: {err}"));
    }
    emit_layout(&app, &layout);
    Ok(layout)
}

/// 拖拽/缩放过程中的实时预览定位：按主显示器范围夹取后立即移动子窗口，不写盘、不广播布局。
#[tauri::command]
pub fn desktop_preview_widget_rect(
    app: AppHandle,
    id: String,
    kind: String,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
) -> Result<(), String> {
    if !is_valid_kind(&kind) {
        return Err(format!("未知组件类型：{kind}"));
    }
    let bounds = windows::primary_bounds(&app);
    let mut rect = WidgetRect {
        x,
        y,
        width,
        height,
    };
    clamp_rect(&mut rect, &kind, &bounds);
    windows::apply_widget_rect(&app, &id, &rect)
}

#[tauri::command]
pub fn desktop_update_widget_config(
    app: AppHandle,
    id: String,
    config: serde_json::Value,
) -> Result<DesktopLayout, String> {
    if !config.is_object() {
        return Err("组件配置必须是对象".into());
    }
    let (layout, ()) = mutate_and_save(&app, |layout, _| {
        let widget = layout
            .widgets
            .iter_mut()
            .find(|w| w.id == id)
            .ok_or_else(|| "组件不存在".to_string())?;
        widget.config = config;
        Ok(())
    })?;
    emit_layout(&app, &layout);
    Ok(layout)
}

#[tauri::command]
pub async fn desktop_set_widget_visible(
    app: AppHandle,
    id: String,
    visible: bool,
) -> Result<DesktopLayout, String> {
    let (layout, widget) = mutate_and_save(&app, |layout, _| {
        if visible && !layout.enabled {
            return Err("桌面组件功能已关闭".into());
        }
        let widget = layout
            .widgets
            .iter_mut()
            .find(|w| w.id == id)
            .ok_or_else(|| "组件不存在".to_string())?;
        widget.visible = visible;
        Ok(widget.clone())
    })?;
    emit_layout(&app, &layout);
    if visible {
        if let Err(err) = windows::create_widget_window(&app, &widget) {
            // 窗口没起来就不能让布局说「可见」：回滚成隐藏，否则界面显示已打开、
            // 桌面上却没有窗口（用户侧表现：点了没反应，还以为保存失败）。
            if let Ok((rolled_back, ())) = mutate_and_save(&app, |layout, _| {
                if let Some(target) = layout.widgets.iter_mut().find(|w| w.id == widget.id) {
                    target.visible = false;
                }
                Ok(())
            }) {
                // 回滚后的布局要广播出去，否则前端还停在「已显示」上。
                emit_layout(&app, &rolled_back);
            }
            return Err(format!("打开组件窗口失败：{err}"));
        }
    } else {
        windows::destroy_widget_window(&app, &id);
    }
    native_icons::apply_for_layout(&layout);
    runtime::sync(&app, &layout);
    Ok(layout)
}

#[tauri::command]
pub fn desktop_set_widget_locked(
    app: AppHandle,
    id: String,
    locked: bool,
) -> Result<DesktopLayout, String> {
    let (layout, ()) = mutate_and_save(&app, |layout, _| {
        let widget = layout
            .widgets
            .iter_mut()
            .find(|w| w.id == id)
            .ok_or_else(|| "组件不存在".to_string())?;
        widget.locked = locked;
        Ok(())
    })?;
    emit_layout(&app, &layout);
    Ok(layout)
}

#[tauri::command]
pub async fn desktop_set_all_visible(
    app: AppHandle,
    visible: bool,
) -> Result<DesktopLayout, String> {
    apply_all_visible(&app, visible)
}

fn apply_all_visible(app: &AppHandle, visible: bool) -> Result<DesktopLayout, String> {
    let (layout, widgets) = mutate_and_save(app, |layout, _| {
        if visible && !layout.enabled {
            return Err("桌面组件功能已关闭".into());
        }
        for widget in &mut layout.widgets {
            widget.visible = visible;
        }
        Ok(layout.widgets.clone())
    })?;
    emit_layout(app, &layout);
    let mut errors = Vec::new();
    if visible {
        for widget in &widgets {
            if let Err(err) = windows::create_widget_window(app, widget) {
                errors.push(format!("{}：{err}", widget.kind));
            }
        }
    } else if let Err(err) = windows::close_all_widget_windows(app) {
        errors.push(err);
    }
    native_icons::apply_for_layout(&layout);
    runtime::sync(app, &layout);
    if errors.is_empty() {
        Ok(layout)
    } else {
        // 部分失败**不再整体报错**：已经打开的组件要留在桌面上，
        // 只把失败明细广播出去（前端显示具体哪个组件、什么原因）。
        emit_widget_errors(app, &errors);
        Ok(layout)
    }
}

/// 双击桌面空白触发：全部组件当前都隐藏时显示全部，否则隐藏全部。
pub fn toggle_all_widgets_from_hook(app: &AppHandle) -> Result<(), String> {
    if !crate::runtime_tasks::is_enabled("desktop") {
        return Ok(());
    }
    let bounds = windows::primary_bounds(app);
    let scale = windows::primary_scale_factor(app);
    let target = {
        let _guard = lock_layout();
        toggle_target_visible(&read_prepared_layout(&bounds, scale))
    };
    let Some(visible) = target else {
        return Ok(());
    };
    apply_all_visible(app, visible)?;
    if !visible {
        // 双击桌面空白把全部组件收起来了：给前端一个提示事件，
        // 让用户知道「组件被隐藏了」并能在面板里一键恢复（2026-12-23 反馈：
        // 组件突然全没了，用户完全不知道发生过什么）。
        let _ = app.emit(DESKTOP_WIDGETS_HIDDEN_EVENT, ());
    }
    Ok(())
}

#[tauri::command]
pub async fn desktop_restore_widgets(app: AppHandle) -> Result<DesktopLayout, String> {
    let bounds = windows::primary_bounds(&app);
    let scale = windows::primary_scale_factor(&app);
    let layout = load_and_persist_prepared(&bounds, scale);
    if let Err(err) = windows::restore_widget_windows(&app) {
        crate::exit_log::exit_log(&format!("[desktop] 恢复组件窗口失败: {err}"));
    }
    emit_layout(&app, &layout);
    Ok(layout)
}

#[tauri::command]
pub async fn desktop_set_feature_enabled(
    app: AppHandle,
    enabled: bool,
) -> Result<DesktopLayout, String> {
    let (layout, ()) = mutate_and_save(&app, |layout, _| {
        layout.enabled = enabled;
        Ok(())
    })?;
    let mut errors = Vec::new();
    if enabled {
        if let Err(err) = windows::apply_layout_windows(&app, &layout) {
            errors.push(err);
        }
        native_icons::apply_for_layout(&layout);
        runtime::sync(&app, &layout);
    } else {
        runtime::stop();
        if let Err(err) = windows::close_all_widget_windows(&app) {
            // 关闭总开关失败也要把真实原因说出来，别笼统报「保存失败」。
            errors.push(err);
        }
        native_icons::apply_for_layout(&layout);
    }
    emit_layout(&app, &layout);
    if !errors.is_empty() {
        emit_widget_errors(&app, &errors);
    }
    Ok(layout)
}

/// 设置组件是否与系统原生桌面内容同时显示；切换失败时回滚设置。
#[tauri::command]
pub async fn desktop_set_show_native_icons(
    app: AppHandle,
    show: bool,
) -> Result<DesktopLayout, String> {
    let set = |value: bool| {
        mutate_and_save(&app, |layout, _| {
            Ok(std::mem::replace(&mut layout.show_native_icons, value))
        })
    };
    let (layout, previous) = set(show)?;
    if let Err(err) = native_icons::try_apply_for_layout(&layout) {
        set(previous)?;
        return Err(err);
    }
    runtime::sync(&app, &layout);
    emit_layout(&app, &layout);
    Ok(layout)
}

#[tauri::command]
pub fn desktop_open_module(app: AppHandle, module_id: String) -> Result<(), String> {
    if !crate::module_policy::MODULE_IDS.contains(&module_id.as_str()) {
        return Err(format!("未知模块：{module_id}"));
    }
    match app.get_webview_window("main") {
        Some(window) => crate::tray::show_and_open_module(&window, &module_id),
        None => crate::tray::show_main_window(&app),
    }
    Ok(())
}

/// 应用退出清理时停止后台行为并恢复系统原生桌面图标。
pub fn restore_native_icons_on_exit() {
    runtime::stop();
    native_icons::restore_if_hidden();
}
