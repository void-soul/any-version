//! 桌面小组件与桌面整理容器。
//!
//! - `models`：布局/组件/桌面项数据结构与组件类型校验；
//! - `layout`：`<data_dir>/desktop_widgets.json` 持久化与主显示器范围夹取；
//! - `items`：枚举用户桌面与公共桌面项（只读），打开与资源管理器定位；
//! - `icons`：桌面项图标提取与缓存；
//! - `host`：Windows 桌面宿主 `SHELLDLL_DefView` 定位与组件子窗口挂接；
//! - `native_icons`：系统原生桌面图标显隐（可选，退出/禁用时恢复）；
//! - `windows`：每个组件一个独立透明无边框桌面原生子窗（随桌面保留，Win+D 不隐藏）；
//! - `runtime`：双击桌面空白切换全部组件；
//! - `commands`：布局与窗口协同命令；`registry`：命令注册表（合流进 app_commands）。
mod commands;
mod display;
mod display_adapt;
mod host;
mod icons;
mod items;
mod layout;
mod models;
mod native_icons;
mod registry;
mod runtime;
mod windows;

#[cfg(test)]
mod display_adapt_tests;
#[cfg(test)]
mod tests;

pub use commands::*;
pub use icons::*;
pub use items::*;
pub use layout::*;
pub use models::*;
pub use native_icons::*;
pub use registry::route;
pub use windows::*;
