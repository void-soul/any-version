//! WebView 通用能力：打开开发者工具、外部页面的右键菜单脚本。

/// 应用外页面（服务预览 iframe / 独立窗口）的右键菜单脚本，替换 WebView2 自带菜单。
pub const FRAME_MENU_SCRIPT: &str = include_str!("../webview_frame_menu.js");

/// 以外部地址打开的顶级窗口使用的脚本：先打标记，再注入同一份菜单脚本。
pub fn external_window_menu_script() -> String {
    format!("window.__kiraExternalWindow = true;\n{FRAME_MENU_SCRIPT}")
}

/// 打开调用方窗口的开发者工具；正式版依赖 Cargo.toml 中 tauri 的 `devtools` 特性。
#[tauri::command]
pub fn app_open_devtools(window: tauri::WebviewWindow) {
    window.open_devtools();
}
