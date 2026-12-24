//! 桌面模块命令注册表。
//!
//! `app_commands.rs` 已达 939 行存量基线（不得增长），桌面模块的命令清单单独放在这里，
//! 由 `app_commands::handler` 经 `desktop::route` 合流到统一入口：
//! 命令名以 `desktop_` 开头的 Invoke 交给本模块生成的 handler，其余继续走原 handler。
use tauri::{ipc::Invoke, Wry};

pub fn route<F>(base: F) -> impl Fn(Invoke<Wry>) -> bool + Send + Sync + 'static
where
    F: Fn(Invoke<Wry>) -> bool + Send + Sync + 'static,
{
    let desktop_dispatch: fn(Invoke<Wry>) -> bool = tauri::generate_handler![
        crate::commands::desktop::desktop_get_layout,
        crate::commands::desktop::desktop_get_screen_bounds,
        crate::commands::desktop::desktop_add_widget,
        crate::commands::desktop::desktop_remove_widget,
        crate::commands::desktop::desktop_update_widget_rect,
        crate::commands::desktop::desktop_preview_widget_rect,
        crate::commands::desktop::desktop_update_widget_config,
        crate::commands::desktop::desktop_set_widget_visible,
        crate::commands::desktop::desktop_set_widget_locked,
        crate::commands::desktop::desktop_set_all_visible,
        crate::commands::desktop::desktop_restore_widgets,
        crate::commands::desktop::desktop_list_items,
        crate::commands::desktop::desktop_get_item_icons,
        crate::commands::desktop::desktop_open_item,
        crate::commands::desktop::desktop_reveal_item,
        crate::commands::desktop::desktop_open_desktop_dir,
        crate::commands::desktop::desktop_set_feature_enabled,
        crate::commands::desktop::desktop_set_show_native_icons,
        crate::commands::desktop::desktop_open_module,
    ];
    move |invoke| {
        if invoke.message.command().starts_with("desktop_") {
            desktop_dispatch(invoke)
        } else {
            base(invoke)
        }
    }
}
