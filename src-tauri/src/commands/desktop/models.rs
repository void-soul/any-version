//! 桌面小组件与桌面整理容器的数据模型（前端字段为 camelCase）。
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub const WIDGET_LABEL_PREFIX: &str = "desktop-widget-";
pub const LAYOUT_VERSION: u32 = 4;

pub const KIND_DESKTOP_CONTAINER: &str = "desktop-container";
pub const KIND_MUSIC: &str = "music";
pub const KIND_TASKS: &str = "tasks";
pub const KIND_FAVORITES: &str = "favorites";
pub const KIND_BUDDY_CREDIT: &str = "buddy-credit";
pub const KIND_BUDDY_2API: &str = "buddy-2api";
pub const KIND_TRANSLATE: &str = "translate";
pub const KIND_PICKY: &str = "picky";
pub const KIND_MIHOMO: &str = "mihomo";
pub const KIND_CLIPBOARD: &str = "clipboard";
pub const KIND_OTP: &str = "otp";
pub const KIND_SCREENSHOT: &str = "screenshot";
pub const KIND_LAUNCHER: &str = "launcher";
pub const KIND_RDP: &str = "rdp";
pub const KIND_CERT: &str = "cert";
pub const KIND_NETWORK: &str = "network";
pub const KIND_HTTP_SERVER: &str = "http-server";
pub const KIND_RTSP_SERVER: &str = "rtsp-server";
pub const KIND_SERVICE: &str = "service";
pub const KIND_API_HISTORY: &str = "api-history";
pub const KIND_AI_USAGE: &str = "ai-usage";
pub const KIND_NEWS: &str = "news";

pub const WIDGET_KINDS: &[&str] = &[
    KIND_DESKTOP_CONTAINER,
    KIND_MUSIC,
    KIND_TASKS,
    KIND_FAVORITES,
    KIND_BUDDY_CREDIT,
    KIND_BUDDY_2API,
    KIND_TRANSLATE,
    KIND_PICKY,
    KIND_MIHOMO,
    KIND_CLIPBOARD,
    KIND_OTP,
    KIND_SCREENSHOT,
    KIND_LAUNCHER,
    KIND_RDP,
    KIND_CERT,
    KIND_NETWORK,
    KIND_HTTP_SERVER,
    KIND_RTSP_SERVER,
    KIND_SERVICE,
    KIND_API_HISTORY,
    KIND_AI_USAGE,
    KIND_NEWS,
];

pub fn is_valid_kind(kind: &str) -> bool {
    WIDGET_KINDS.contains(&kind)
}

/// 布局中是否已有同一类型的组件（每种组件只允许添加一个）。
pub fn has_same_widget(layout: &DesktopLayout, kind: &str) -> bool {
    layout.widgets.iter().any(|w| w.kind == kind)
}

/// 组件 kind 对应的所属模块；不归属单一模块（如容器）返回 None。
pub fn module_of_kind(kind: &str) -> Option<&'static str> {
    match kind {
        KIND_MUSIC => Some("music"),
        KIND_TASKS => Some("tasks"),
        KIND_FAVORITES => Some("favorites"),
        KIND_BUDDY_CREDIT | KIND_BUDDY_2API => Some("buddy"),
        KIND_TRANSLATE => Some("translate"),
        KIND_PICKY => Some("picky"),
        KIND_MIHOMO => Some("mihomo"),
        KIND_CLIPBOARD => Some("clipboard"),
        KIND_OTP => Some("otp"),
        KIND_SCREENSHOT => Some("screenshot"),
        KIND_LAUNCHER => Some("launcher"),
        KIND_RDP => Some("rdp"),
        KIND_CERT => Some("cert"),
        KIND_NETWORK => Some("network"),
        KIND_HTTP_SERVER => Some("httpServer"),
        KIND_RTSP_SERVER => Some("rtspServer"),
        KIND_SERVICE => Some("node"),
        KIND_API_HISTORY => Some("api"),
        KIND_AI_USAGE => Some("ai"),
        KIND_NEWS => Some("news"),
        _ => None,
    }
}

/// 各类型组件的默认尺寸（物理像素，逻辑上按 1x 设计）。
pub fn default_size(kind: &str) -> (u32, u32) {
    match kind {
        KIND_DESKTOP_CONTAINER => (440, 380),
        KIND_MUSIC => (340, 148),
        KIND_TASKS => (320, 340),
        KIND_FAVORITES => (340, 300),
        KIND_BUDDY_CREDIT => (340, 240),
        KIND_BUDDY_2API => (340, 230),
        KIND_TRANSLATE => (360, 250),
        KIND_PICKY => (340, 300),
        KIND_MIHOMO => (340, 240),
        KIND_CLIPBOARD => (340, 320),
        KIND_OTP => (340, 320),
        KIND_SCREENSHOT => (340, 280),
        KIND_LAUNCHER => (340, 300),
        KIND_RDP => (320, 270),
        KIND_CERT => (340, 280),
        KIND_NETWORK => (340, 230),
        KIND_HTTP_SERVER => (320, 220),
        KIND_RTSP_SERVER => (340, 230),
        KIND_SERVICE => (340, 260),
        KIND_API_HISTORY => (360, 280),
        KIND_AI_USAGE => (340, 260),
        KIND_NEWS => (360, 320),
        _ => (300, 220),
    }
}

/// 各类型组件的最小尺寸。
pub fn min_size(kind: &str) -> (u32, u32) {
    match kind {
        KIND_DESKTOP_CONTAINER => (280, 220),
        KIND_MUSIC => (260, 112),
        KIND_TASKS => (240, 180),
        KIND_FAVORITES => (260, 180),
        KIND_BUDDY_CREDIT => (260, 160),
        KIND_BUDDY_2API => (260, 160),
        KIND_TRANSLATE => (280, 180),
        KIND_PICKY => (260, 180),
        KIND_MIHOMO => (260, 170),
        KIND_CLIPBOARD => (260, 180),
        KIND_OTP => (260, 180),
        KIND_SCREENSHOT => (260, 180),
        KIND_LAUNCHER => (260, 180),
        KIND_RDP => (240, 170),
        KIND_CERT => (260, 180),
        KIND_NETWORK => (260, 160),
        KIND_HTTP_SERVER => (240, 140),
        KIND_RTSP_SERVER => (250, 150),
        KIND_SERVICE => (260, 160),
        KIND_API_HISTORY => (280, 180),
        KIND_AI_USAGE => (260, 160),
        KIND_NEWS => (280, 180),
        _ => (200, 140),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WidgetRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// 主显示器工作区（物理像素坐标）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenBounds {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// 旧布局可能没有 version 字段，按 0 处理以便 `normalize_layout` 迁移。
fn default_version() -> u32 {
    0
}

fn default_true() -> bool {
    true
}

fn default_scale_factor() -> f64 {
    1.0
}

fn empty_config() -> Value {
    Value::Object(Map::new())
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DesktopWidget {
    pub id: String,
    pub kind: String,
    #[serde(default)]
    pub x: i32,
    #[serde(default)]
    pub y: i32,
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
    #[serde(default = "default_true")]
    pub visible: bool,
    #[serde(default)]
    pub locked: bool,
    #[serde(default = "empty_config")]
    pub config: Value,
    /// 相对工作区可放置行程的水平锚点（0..1）；分辨率变化时按锚点重算，避免往返累积偏差。
    #[serde(default)]
    pub anchor_x: Option<f64>,
    #[serde(default)]
    pub anchor_y: Option<f64>,
}

impl DesktopWidget {
    pub fn rect(&self) -> WidgetRect {
        WidgetRect {
            x: self.x,
            y: self.y,
            width: self.width,
            height: self.height,
        }
    }

    pub fn set_rect(&mut self, rect: WidgetRect) {
        self.x = rect.x;
        self.y = rect.y;
        self.width = rect.width;
        self.height = rect.height;
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DesktopLayout {
    #[serde(default = "default_version")]
    pub version: u32,
    /// 桌面组件功能总开关：关闭后关闭全部组件窗口并恢复系统原生桌面内容（组件布局保留）。
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// 组件与系统原生桌面内容（图标）同时显示；默认关闭，即有组件时只显示组件。
    #[serde(default)]
    pub show_native_icons: bool,
    #[serde(default)]
    pub widgets: Vec<DesktopWidget>,
    /// 当前保存的 x/y/width/height 所属的工作区；用于识别下次显示环境是否变化。
    #[serde(default)]
    pub work_area: Option<ScreenBounds>,
    /// 保存布局时主显示器缩放因子（物理像素尺寸换算基准）。
    #[serde(default = "default_scale_factor")]
    pub scale_factor: f64,
}

impl Default for DesktopLayout {
    fn default() -> Self {
        Self {
            version: LAYOUT_VERSION,
            enabled: true,
            show_native_icons: false,
            widgets: Vec::new(),
            work_area: None,
            scale_factor: default_scale_factor(),
        }
    }
}

/// 桌面项（用户桌面 + 公共桌面枚举结果）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DesktopItem {
    pub path: String,
    pub name: String,
    /// folder | shortcut | file
    pub kind: String,
    /// user | public
    pub source: String,
    pub modified_ms: u64,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ItemIcon {
    pub path: String,
    pub icon: Option<String>,
}
