//! 贴图右键菜单：用系统原生菜单弹出（贴图窗口往往只有图片大小，
//! 网页内菜单位置会被窗口边界裁切）。菜单文案由前端按当前语言传入。
use serde::Deserialize;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::AppHandle;

/// 透明度子菜单可选百分比（从高到低）。
const OPACITY_PRESETS: &[u32] = &[100, 90, 80, 70, 60, 50, 40, 30, 20];

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PinMenuLabels {
    pub edit: String,
    pub invert: String,
    pub opacity: String,
    pub reset_size: String,
    pub open_folder: String,
    pub devtools: String,
    pub close: String,
}

/// 在指定贴图窗口上弹出原生右键菜单。菜单项 id 会通过窗口的 `on_menu_event`
/// 回调以 `screenshot-pin-action` 事件发回前端。
pub fn popup_pin_menu(
    app: &AppHandle,
    window: &tauri::WebviewWindow,
    labels: &PinMenuLabels,
    invert: bool,
    opacity: u32,
) -> Result<(), String> {
    let edit = MenuItem::with_id(app, "edit", &labels.edit, true, None::<&str>)
        .map_err(|e| format!("创建菜单项失败: {e}"))?;
    let invert_item =
        CheckMenuItem::with_id(app, "invert", &labels.invert, true, invert, None::<&str>)
            .map_err(|e| format!("创建菜单项失败: {e}"))?;
    let reset = MenuItem::with_id(app, "reset", &labels.reset_size, true, None::<&str>)
        .map_err(|e| format!("创建菜单项失败: {e}"))?;
    let close = MenuItem::with_id(app, "close", &labels.close, true, None::<&str>)
        .map_err(|e| format!("创建菜单项失败: {e}"))?;
    let devtools = MenuItem::with_id(app, "devtools", &labels.devtools, true, None::<&str>)
        .map_err(|e| format!("创建菜单项失败: {e}"))?;
    let separator =
        PredefinedMenuItem::separator(app).map_err(|e| format!("创建菜单分隔线失败: {e}"))?;

    let mut opacity_items = Vec::new();
    for preset in OPACITY_PRESETS {
        let id = format!("opacity:{preset}");
        let text = format!("{preset}%");
        let item = CheckMenuItem::with_id(app, id, text, true, *preset == opacity, None::<&str>)
            .map_err(|e| format!("创建透明度菜单项失败: {e}"))?;
        opacity_items.push(item);
    }
    let opacity_refs: Vec<&dyn tauri::menu::IsMenuItem<tauri::Wry>> =
        opacity_items.iter().map(|item| item as _).collect();
    let opacity_menu = Submenu::with_items(app, &labels.opacity, true, &opacity_refs)
        .map_err(|e| format!("创建透明度子菜单失败: {e}"))?;

    let items: Vec<&dyn tauri::menu::IsMenuItem<tauri::Wry>> = vec![
        &edit,
        &invert_item,
        &opacity_menu,
        &reset,
        &separator,
        &devtools,
        &close,
    ];
    let menu = Menu::with_items(app, &items).map_err(|e| format!("创建贴图菜单失败: {e}"))?;
    window
        .popup_menu(&menu)
        .map_err(|e| format!("弹出贴图菜单失败: {e}"))
}

/// 媒体贴图（录制视频/GIF）右键菜单：仅保留打开所在文件夹、恢复预览大小与关闭。
pub fn popup_media_pin_menu(
    app: &AppHandle,
    window: &tauri::WebviewWindow,
    labels: &PinMenuLabels,
) -> Result<(), String> {
    let open_folder =
        MenuItem::with_id(app, "open_folder", &labels.open_folder, true, None::<&str>)
            .map_err(|e| format!("创建菜单项失败: {e}"))?;
    let reset = MenuItem::with_id(app, "reset", &labels.reset_size, true, None::<&str>)
        .map_err(|e| format!("创建菜单项失败: {e}"))?;
    let close = MenuItem::with_id(app, "close", &labels.close, true, None::<&str>)
        .map_err(|e| format!("创建菜单项失败: {e}"))?;
    let devtools = MenuItem::with_id(app, "devtools", &labels.devtools, true, None::<&str>)
        .map_err(|e| format!("创建菜单项失败: {e}"))?;
    let separator =
        PredefinedMenuItem::separator(app).map_err(|e| format!("创建菜单分隔线失败: {e}"))?;
    let items: Vec<&dyn tauri::menu::IsMenuItem<tauri::Wry>> =
        vec![&open_folder, &reset, &separator, &devtools, &close];
    let menu = Menu::with_items(app, &items).map_err(|e| format!("创建贴图菜单失败: {e}"))?;
    window
        .popup_menu(&menu)
        .map_err(|e| format!("弹出贴图菜单失败: {e}"))
}
