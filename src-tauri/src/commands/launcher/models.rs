use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// 分类数据模型
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Classification {
    pub id: i64,
    pub parent_id: Option<i64>,
    pub name: String,
    /// 0: 普通分类, 1: 关联文件夹, 2: 聚合分类
    pub classification_type: i32,
    pub data: ClassificationData,
    pub shortcut_key: Option<String>,
    pub global_shortcut_key: bool,
    pub order: i32,
    #[serde(default)]
    pub child_list: Option<Vec<Classification>>,
    #[serde(default)]
    pub item_count: Option<usize>,
}

/// 删除分类的结果：两种模式共用（级联只看 deleted_*，迁移只看 moved_* 与 deleted_categories）。
///
/// 前端拿它给用户一个明确的交代（「删了 3 个子分类 / 12 个项目」或「迁移了 2 个子分类 / 9 个项目」），
/// 而不是只说一句「已删除」。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteClassificationResult {
    pub deleted_categories: usize,
    pub deleted_items: usize,
    pub moved_categories: usize,
    pub moved_items: usize,
}

/// 分类附加数据
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ClassificationData {
    pub icon: Option<String>,
    pub associate_folder_path: Option<String>,
    pub associate_folder_hidden_items: Option<String>,
    #[serde(default = "default_layout")]
    pub item_layout: String,
    #[serde(default = "default_sort")]
    pub item_sort: String,
    pub item_column_number: Option<i32>,
    pub item_icon_size: Option<i32>,
    #[serde(default = "default_show_only")]
    pub item_show_only: String,
    #[serde(default)]
    pub fixed: bool,
    #[serde(default)]
    pub exclude_search: bool,
    /// 默认收缩全部子分组（true 时打开启动器后该分类下的所有子分组默认折叠）
    #[serde(default)]
    pub default_collapsed: bool,
    /// 聚合分类（classification_type = 2）展示的项目数量上限，默认 20
    #[serde(default)]
    pub aggregate_item_count: Option<i32>,
    /// 聚合分类的排序方式：openNumber（启动次数）/ lastOpen（最近启动）/ name（名称）
    #[serde(default)]
    pub aggregate_sort: Option<String>,
}

fn default_layout() -> String { "default".to_string() }
fn default_sort() -> String { "default".to_string() }
fn default_show_only() -> String { "default".to_string() }

/// 启动项数据模型
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: i64,
    pub classification_id: i64,
    pub name: String,
    /// 类型: 0:文件/应用, 1:文件夹, 2:网址, 3:系统, 4:Appx, 5:多项目
    pub item_type: i32,
    pub data: ItemData,
    pub shortcut_key: Option<String>,
    pub global_shortcut_key: bool,
    pub order: i32,
}

/// 多项目子条目
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct MultiItemEntry {
    pub name: String,
    pub target: String,
    pub params: Option<String>,
    pub run_as_admin: bool,
    pub delay_ms: u64,
}

/// 启动项附加数据
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ItemData {
    pub start_location: Option<String>,
    pub target: Option<String>,
    pub params: Option<String>,
    #[serde(default)]
    pub run_as_admin: bool,
    pub icon: Option<String>,
    pub html_icon: Option<String>,
    pub remark: Option<String>,
    #[serde(default)]
    pub icon_background_color: bool,
    /// 图标背景色块的色值（hex，如 "#0078D7"）；None 时用默认蓝色
    #[serde(default)]
    pub icon_background_color_value: Option<String>,
    #[serde(default)]
    pub fixed_icon: bool,
    #[serde(default)]
    pub multi_items_time_interval: i64,
    pub multi_items: Option<Vec<MultiItemEntry>>,
    /// 最近一次检测是否存在（持久化，None=未检测）
    #[serde(default)]
    pub exists: Option<bool>,
    /// 最近一次检测时间（unix 秒），None=未检测
    #[serde(default)]
    pub checked_at: Option<i64>,
    /// 启动次数（由数据库 open_number 累计）
    #[serde(default)]
    pub open_number: i64,
    /// 最近一次启动时间（unix 毫秒）
    #[serde(default)]
    pub last_open: i64,
}

/// 启动项检测结果
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemCheckResult {
    pub item_id: i64,
    pub exists: bool,
    /// 项目名称（供前端实时显示检测到哪一项）
    pub name: String,
    /// 网页类项目检测后自动更新的图标（base64），未变更为 None
    pub icon: Option<String>,
    /// 网页类项目检测后自动更新的标题，未变更为 None
    pub title: Option<String>,
}

/// 检测进度事件载荷（每检测完一项 emit 一次，实时呈现结果）
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckProgress {
    pub done: usize,
    pub total: usize,
    /// 当前刚检测完的项目 id（实时高亮结果）
    pub item_id: i64,
    /// 当前刚检测完的项目名称（显示正在检测什么）
    pub name: String,
    /// 该项目是否存在
    pub exists: bool,
    /// 网页类项目更新后的图标（base64），未变更为 None
    pub icon: Option<String>,
    /// 网页类项目更新后的标题，未变更为 None
    pub title: Option<String>,
    /// 是否因用户停止而中止
    pub stopped: bool,
}

/// 启动器配置
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LauncherSetting {
    /// 遗留字段：旧版本用于激活「启动」模块的主热键。
    /// 现已统一到 `module_hotkeys`（所有顶级模块快捷键平等，含「启动」= "launcher"）。
    /// 读取时由 `db::get_settings` 自动迁移进 `module_hotkeys["launcher"]` 并清空本字段。
    #[serde(default)]
    pub show_hide_shortcut_key: String,
    /// 各顶级模块的独立唤起快捷键：module_id -> 热键字符串（如 "F2"、"Win+V"）。
    /// 所有模块（含「启动」= "launcher"）地位平等，三段式切换：
    /// 程序隐藏则唤起并切到该模块；已激活则切换到该模块；正处该模块则隐藏。
    #[serde(default = "default_module_hotkeys")]
    pub module_hotkeys: HashMap<String, String>,
    /// 独立「划词翻译」热键：在任意程序选中文本后按下，读取选中文本并悬浮翻译。
    /// 与「翻译」模块热键（唤起模块面板看历史）相互独立。默认 F6。
    #[serde(default = "default_selection_translate_hotkey")]
    pub selection_translate_hotkey: String,
    /// 独立「思维导图速记」热键：呼出节点速记悬浮窗，随手把内容记进导图为节点。
    /// 与「思维导图」模块热键（唤起模块面板）相互独立。默认 Shift+F3。
    #[serde(default = "default_mindmap_quick_hotkey")]
    pub mindmap_quick_hotkey: String,
    /// 独立「思维导图贴纸」热键：呼出贴纸速记悬浮窗，必须先选目标文档。
    /// 默认 Shift+F4。
    #[serde(default = "default_mindmap_sticker_hotkey")]
    pub mindmap_sticker_hotkey: String,
    /// 独立「文件搜索」热键：全局呼出 Everything 式文件搜索悬浮窗。默认 Ctrl+Alt+Space。
    /// 空串 = 不注册（用户主动清除后可禁用）。
    #[serde(default = "default_file_search_hotkey")]
    pub file_search_hotkey: String,
    /// 音乐播放器「播放/暂停」热键：直接驱动后端播放器，主窗口隐藏/托盘状态下同样生效。
    /// 未设置时为空串（不注册）。默认留空，由用户在音乐播放器设置里录制。
    #[serde(default)]
    pub music_play_pause_hotkey: String,
    /// 音乐播放器「上一首」热键
    #[serde(default)]
    pub music_prev_hotkey: String,
    /// 音乐播放器「下一首」热键
    #[serde(default)]
    pub music_next_hotkey: String,
    /// 独立「截图」热键：冻结屏幕并进入区域框选/标注。默认 Ctrl+F1。
    #[serde(default = "default_screenshot_hotkey")]
    pub screenshot_hotkey: String,
    /// 截图保存目录；空串 = `<data_dir>/Screenshots`。
    #[serde(default)]
    pub screenshot_save_dir: String,
    /// 截图 OCR 引擎：空串或 "offline" = 优先离线 PP-OCRv6（失败回退系统 OCR），
    /// "system" = 仅使用 Windows.Media.Ocr。
    #[serde(default)]
    pub screenshot_ocr_engine: String,
    /// 截图模块内快捷键覆盖：动作 id -> 热键字符串（缺省 = 使用内置默认键位）。
    #[serde(default)]
    pub screenshot_shortcuts: HashMap<String, String>,
    /// 截图复制（图像或文件）成功后自动关闭浮层；默认 false（保留浮层继续标注）。
    #[serde(default)]
    pub screenshot_close_after_copy: bool,
    /// 截图保存（含另存为）成功后自动关闭浮层；默认 false。
    #[serde(default)]
    pub screenshot_close_after_save: bool,
    // ---- 视图设置（全局，应用到所有分类）----
    /// 项目图标大小（px），默认 32
    #[serde(default = "default_item_icon_size")]
    pub item_icon_size: i32,
    /// 网格列数（0 = 自适应），默认 0
    #[serde(default)]
    pub item_column_number: i32,
    /// 卡片密度：compact / cozy / spacious，默认 cozy
    #[serde(default = "default_card_density")]
    pub card_density: String,
    /// 是否显示项目名称，默认 true
    #[serde(default = "default_show_item_name")]
    pub show_item_name: bool,
    /// 是否显示图标背景色块，默认 false
    #[serde(default)]
    pub icon_background_color: bool,
    /// 项目文字大小（px），默认 12
    #[serde(default = "default_item_font_size")]
    pub item_font_size: i32,
    /// 是否只显示有效项目（检测结果存在 且 未检测过也视为有效），默认 false = 显示全部
    #[serde(default)]
    pub show_only_valid: bool,
    /// 项目卡片圆角（px），默认 12
    #[serde(default = "default_item_radius")]
    pub item_radius: i32,
    /// 是否显示项目卡片边框，默认 true
    #[serde(default = "default_item_border")]
    pub item_border: bool,
    /// 分类文字大小（px），默认 12
    #[serde(default = "default_category_font_size")]
    pub category_font_size: i32,
    /// 分类（分组）之间的垂直间距（px），默认 24
    #[serde(default = "default_category_gap")]
    pub category_gap: i32,
    /// 全局外部编辑器（可执行文件路径或 PATH 上的命令，如 "code"）。
    /// 思维导图节点「文件」点击时优先用它打开：支持 `{file}` 占位符（替换为文件
    /// 绝对路径）；未包含占位符时把文件路径追加为最后一个参数。
    /// 空串 = 未配置，回退资源管理器定位（launcher_reveal_file）。
    #[serde(default)]
    pub external_editor: String,
    /// 快捷搜索的网页搜索引擎（搜索框输入「bd 关键词」即可直接搜索）。
    /// 老配置缺失该字段时自动回退到内置默认源。
    #[serde(default = "default_web_search_sources")]
    pub web_search_sources: Vec<WebSearchSource>,
}

fn default_module_hotkeys() -> HashMap<String, String> {
    let mut m = HashMap::new();
    m.insert("launcher".to_string(), "Alt+Space".to_string());
    m
}
pub fn default_selection_translate_hotkey() -> String {
    "F6".to_string()
}
pub fn default_mindmap_quick_hotkey() -> String {
    "Shift+F3".to_string()
}
pub fn default_mindmap_sticker_hotkey() -> String {
    "Shift+F4".to_string()
}
pub fn default_file_search_hotkey() -> String {
    "Ctrl+Alt+Space".to_string()
}
pub fn default_screenshot_hotkey() -> String {
    "Ctrl+F1".to_string()
}
fn default_item_icon_size() -> i32 {
    32
}
fn default_card_density() -> String {
    "cozy".to_string()
}
fn default_show_item_name() -> bool {
    true
}
fn default_item_font_size() -> i32 {
    12
}
fn default_item_radius() -> i32 {
    12
}
fn default_item_border() -> bool {
    true
}
fn default_category_font_size() -> i32 {
    12
}
fn default_category_gap() -> i32 {
    24
}

impl Default for LauncherSetting {
    fn default() -> Self {
        Self {
            show_hide_shortcut_key: String::new(),
            module_hotkeys: default_module_hotkeys(),
            selection_translate_hotkey: default_selection_translate_hotkey(),
            mindmap_quick_hotkey: default_mindmap_quick_hotkey(),
            mindmap_sticker_hotkey: default_mindmap_sticker_hotkey(),
            file_search_hotkey: default_file_search_hotkey(),
            music_play_pause_hotkey: String::new(),
            music_prev_hotkey: String::new(),
            music_next_hotkey: String::new(),
            screenshot_hotkey: default_screenshot_hotkey(),
            screenshot_save_dir: String::new(),
            screenshot_ocr_engine: String::new(),
            screenshot_shortcuts: HashMap::new(),
            screenshot_close_after_copy: false,
            screenshot_close_after_save: false,
            item_icon_size: default_item_icon_size(),
            item_column_number: 0,
            card_density: default_card_density(),
            show_item_name: default_show_item_name(),
            icon_background_color: false,
            show_only_valid: false,
            item_font_size: default_item_font_size(),
            item_radius: default_item_radius(),
            item_border: default_item_border(),
            category_font_size: default_category_font_size(),
            category_gap: default_category_gap(),
            external_editor: String::new(),
            web_search_sources: default_web_search_sources(),
        }
    }
}

/// 网页搜索源
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebSearchSource {
    pub id: String,
    pub keyword: String,
    pub name: String,
    pub url: String,
    pub description: Option<String>,
}

pub fn default_web_search_sources() -> Vec<WebSearchSource> {
    vec![
        WebSearchSource {
            id: "1".to_string(),
            keyword: "bd".to_string(),
            name: "百度".to_string(),
            url: "https://www.baidu.com/s?wd=%s".to_string(),
            description: Some("百度搜索".to_string()),
        },
        WebSearchSource {
            id: "2".to_string(),
            keyword: "gg".to_string(),
            name: "Google".to_string(),
            url: "https://www.google.com/search?q=%s".to_string(),
            description: Some("Google 搜索".to_string()),
        },
        WebSearchSource {
            id: "3".to_string(),
            keyword: "gh".to_string(),
            name: "GitHub".to_string(),
            url: "https://github.com/search?q=%s".to_string(),
            description: Some("GitHub 代码与仓库搜索".to_string()),
        },
        WebSearchSource {
            id: "4".to_string(),
            keyword: "bing".to_string(),
            name: "必应".to_string(),
            url: "https://cn.bing.com/search?q=%s".to_string(),
            description: Some("微软必应搜索".to_string()),
        },
        WebSearchSource {
            id: "5".to_string(),
            keyword: "bili".to_string(),
            name: "哔哩哔哩".to_string(),
            url: "https://search.bilibili.com/all?keyword=%s".to_string(),
            description: Some("B站视频搜索".to_string()),
        },
    ]
}

/// 扫描程序/快捷方式条目
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScannedProgram {
    pub name: String,
    pub target: String,
    pub params: Option<String>,
    pub icon: Option<String>,
    pub category: Option<String>,
    pub is_dir: bool,
}

/// 扫描到的 Appx / UWP 应用
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppxItem {
    pub display_name: String,
    pub family_name: String,
    pub app_id: String,
    pub logo: Option<String>,
    pub installed_path: Option<String>,
}

/// 抓取网页元数据
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UrlMetadata {
    pub title: String,
    pub icon: Option<String>,
    pub url: String,
}

/// 快捷方式解析信息
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShortcutInfo {
    pub name: String,
    pub target_path: String,
    pub arguments: String,
    pub working_dir: String,
    pub icon_path: Option<String>,
    pub is_dir: bool,
    pub icon_base64: Option<String>,
}

// 浏览器书签导入结果（该功能已移到收藏模块，结构体一并删除）
