use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// 整流器类开关的 serde 默认值：**开**。
///
/// 不能用裸 `#[serde(default)]`（那等于 false）：这些开关缺失时应当按「启用」处理，
/// 否则老配置反序列化出来会静默把整流行为关掉。
fn proxy_default_true() -> bool {
    true
}

/// 代理服务器配置
///
/// 纯供应商模型下：供应商只讲一种协议（ProxyConfig.outbound_protocol），
/// 端点 URL 单一（upstream_base_url）。每次启动一个独立实例，由工具的
/// 支持协议列表（inbound_protocols）注册入站路由，出站协议 = 供应商协议。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProxyConfig {
    /// 监听地址
    pub listen_address: String,
    /// 监听端口
    pub listen_port: u16,
    /// 日志来源标识：区分「2API 服务」与「AI 工具模型代理」的请求日志。
    /// 2API 传 `"2api"`、AI 工具代理传 `"ai"`，面板按它过滤。默认空串（老调用方）。
    #[serde(default)]
    pub source: String,
    /// 本地代理鉴权 token（每次启动随机生成；工具通过 Authorization: Bearer /
    /// x-api-key / x-goog-api-key 携带）。
    #[serde(default)]
    pub auth_token: String,
    /// 是否允许无鉴权访问。**必须显式声明**，不再用「auth_token 为空」隐式表达。
    /// 仅用于：协同房间代理（有独立 X-Collab-Token / hooks 校验）与 2API 本机服务。
    /// 其余路径一律要求非空 token，避免上游 API Key 被任意本机进程冒用。
    #[serde(default)]
    pub allow_unauthenticated: bool,

    // ─── 协议 ───
    /// 入站协议列表：工具支持的协议（"anthropic" | "openai" | "google"）
    /// 代理为其中每种协议注册对应路由，全部转发到同一出站协议。
    #[serde(default)]
    pub inbound_protocols: Vec<String>,
    /// 出站协议：发往上游的协议（同上，= 供应商 protocol）
    pub outbound_protocol: String,
    /// 转换模式（冗余观测字段）："none" | "a2o" | "o2a" | "a2g" | "g2a" | "o2g" | "g2o"
    #[serde(default)]
    pub conversion_mode: String,

    /// 上游 API Key
    pub upstream_api_key: String,
    /// 上游协议端点 URL（供应商 base_url，单一）
    #[serde(default, alias = "upstream_openai_url")]
    pub upstream_base_url: String,

    /// 协议回退端点（出站协议为 anthropic 且上游不兼容时，切到该 openai 端点重发）。
    /// 由启动时代理配置构建填充：持有"另一协议"的 URL 与 key。
    #[serde(default)]
    pub fallback_base_url: String,
    #[serde(default)]
    pub fallback_api_key: String,

    /// **渠道校验兜底 base**：上游用「渠道强校验」拒绝（业务码 `11-128` / `11128`）时，
    /// 换到该 base 下的同一端点重发一次。
    ///
    /// 只有 WorkBuddy 后端用得上（它把 `/v2` 的调用按渠道校验拦下，但 `/console` 放行），
    /// 由 2API 的 `build_proxy_config` 填 `https://copilot.tencent.com/console`。
    /// `None` = 该能力完全关闭 —— 通用 AI 代理与聚合**逐字节不受影响**。
    #[serde(default)]
    pub channel_check_alt_base_url: Option<String>,

    /// 跨供应商路由：实际模型名 B → 该模型所属供应商的上游端点 + key。
    /// 命中时用其端点/key，否则回退到全局 upstream_base_url / upstream_api_key。
    /// 用于支持「大模型」与「辅助模型」分属不同供应商的场景。
    #[serde(default)]
    pub model_routes: HashMap<String, ModelRoute>,

    /// 全局（主供应商）自定义上游请求头；模型路由命中时用该路由自己的 headers。
    #[serde(default)]
    pub upstream_headers: Vec<UpstreamHeader>,

    /// 全局（主供应商）端点拼接时「要不要补 `/v1`」：None = 自动（URL 结尾已是 /v1 就不补）。
    /// 由启动时代理配置按供应商的 `openai_include_v1` / `anthropic_include_v1` 填充。
    #[serde(default)]
    pub upstream_include_v1: Option<bool>,

    /// 上游是否指向**本地聚合服务**。是则代理不再自己做「整流重试 + 协议回退」：
    /// 聚合自己已经会失败切换、冷却与协议转换，代理再叠一层只会放大重试次数。
    #[serde(default)]
    pub upstream_is_aggregate: bool,

    /// GET /v1/models 时用上游的哪个路径（相对 `upstream_base_url`）。
    /// 默认 "/models"（OpenAI 惯例）。有些后端的模型目录不在这儿 ——
    /// 如 WorkBuddy 是 "/enterprises/personal/models"，配错了客户端就枚举不到模型。
    #[serde(default = "default_models_path")]
    pub models_path: String,

    /// `/v1/models` 是否滤掉非聊天模型（图像/视频/内部功能）。
    /// 默认关（OpenAI 形状的供应商不需要）；把图像模型混在目录里的后端要开
    /// （WorkBuddy 的 `hunyuan-image-alpha` 之类），否则客户端枚举到却调不通。
    #[serde(default)]
    pub models_filter_non_chat: bool,

    /// 强制对上游发流式请求，客户端要非流式时由代理聚合 SSE 后回一个普通 JSON。
    ///
    /// 用于「上游只收流式」的后端（如 WorkBuddy 的 `copilot.tencent.com`，非流式
    /// 直接返回 `Non-stream chat request is currently not supported`）。默认关，
    /// 因为对支持非流式的上游来说强流式没有收益、还会让代理多一层聚合开销。
    #[serde(default)]
    pub force_upstream_stream: bool,

    /// **单次重试预算**：每请求最多只允许一次兜底重试，不再叠加整流/回退重试。
    ///
    /// 2API 用它收敛上游调用次数（上游风控收紧时，一次客户端请求连打多次同一账号
    /// 会把警告推成封禁）；默认关，通用 AI 代理保持既有行为。
    #[serde(default)]
    pub single_retry: bool,

    /// **截断流检测**：上游返回 200、已转发内容帧，却既没有 `finish_reason` 也没有
    /// `[DONE]` 就结束 —— 此时必须让客户端看到失败，不能补一个「正常说完」的收尾，
    /// 否则半截回答会被当成完整答案（Anthropic 客户端且会永久等 `message_stop`）。
    ///
    /// 默认开。个别供应商确实不发这两个标记时可关掉，恢复「循环结束即完成」的旧行为。
    #[serde(default = "proxy_default_true")]
    pub stream_truncation_guard: bool,

    /// **纯思考轮次兜底**：整轮只有思考、没有正文也没有工具调用时，把思考原文
    /// 同时作为正文下发（`reasoning_content` 原样保留）。
    ///
    /// 思考型模型「只想不答」的轮次里，OpenAI 形态客户端会把空白正文渲染成
    /// 「什么都没输出」。流式补帧插在 `finish_reason` **之前**（客户端见 finish 就停累积）。
    /// 默认开；关掉时逐字节恢复旧行为。
    #[serde(default = "proxy_default_true")]
    pub reasoning_as_content: bool,

    /// **WorkBuddy 会话头族**：给上游补 `X-Conversation-ID` / `X-Conversation-Request-ID`
    /// / `X-Conversation-Message-ID` / `X-Trace-ID`（会话级与轮级全轮恒定，消息级与 trace
    /// 每次出站尝试新生成）。
    ///
    /// 后端按「会话」聚合与灰度，缺这些头会让每个请求在它眼里都是匿名一次性会话
    ///（参考实现称旧行为「会把被灰度的账号判死刑」）。只有 2API 需要，默认关。
    #[serde(default)]
    pub workbuddy_session_headers: bool,

    /// 目标模型 ID（请求体写入的"实际模型 B"）
    pub target_model: String,
    /// 请求超时（秒）
    pub timeout_secs: u64,
    /// 模型别名映射（伪装）：声明名 C → 实际模型 B
    #[serde(default)]
    pub model_aliases: HashMap<String, String>,
    /// 默认模型（当别名无匹配时使用）
    #[serde(default)]
    pub default_model: Option<String>,

    // ─── 统计归属（强制，修正原硬编码 "proxy"）───
    /// 归属工具 ID（用于 SQLite 落库，如 "claude-code"）
    pub tool_id: String,
    /// 归属供应商 ID
    #[serde(default)]
    pub provider_id: String,

    // ─── 整流器开关 ───
    #[serde(default)]
    pub rectifier_enabled: bool,
    #[serde(default)]
    pub rectifier_thinking_signature: bool,
    #[serde(default)]
    pub rectifier_thinking_budget: bool,
    #[serde(default)]
    pub rectifier_media_fallback: bool,
    /// 纯文本模型预判：按已确认的纯文本模型注册表，发送前就剥掉图片块
    /// （抄 cc-switch 的 `request_media_heuristic`；与「上游报错后降级」是两条独立路径）
    #[serde(default)]
    pub rectifier_media_heuristic: bool,
    /// 协议不匹配整流：剥离转换后仍残留的协议专有字段（如 Anthropic thinking 落到 OpenAI 上游）
    #[serde(default = "proxy_default_true")]
    pub rectifier_protocol_mismatch: bool,
    /// 工具 schema 的 `enum` 缺 `type` 时按枚举值补类型。
    ///
    /// 严格上游（Kimi 系）对省略 `type` 的枚举节点回 `11133 Invalid request parameters`；
    /// 补上不影响语义（枚举值的类型本来就唯一）。推不出来的（混合类型 / 含 null / 空枚举）
    /// 一律不动，交给上游原样报错。默认开。
    #[serde(default = "proxy_default_true")]
    pub rectifier_tool_enum_type: bool,
    /// 工具调用方言优化 —— 见 `proxy::xml_tools`。上游不把工具调用翻回标准 `tool_calls` 时
    /// （模型把调用当正文文本吐回来），自动还原成客户端能执行的结构；内部自动试全部方言。
    ///
    /// **默认开**：对正常模型无害（它们返回标准 `tool_calls`，解析器直接跳过），
    /// 对特殊模型是雪中送炭。
    #[serde(default = "proxy_default_true")]
    pub rectifier_toolcall_dialect: bool,

    // ─── 优化器开关 ───
    #[serde(default)]
    pub optimizer_enabled: bool,
    #[serde(default)]
    pub optimizer_cache_injection: bool,
    #[serde(default)]
    pub optimizer_thinking: bool,
    #[serde(default)]
    pub optimizer_deepseek: bool,

    // ─── 协同上下文（可选，协同派发时设置，用于代理 → 前端事件推送）───
    #[serde(skip)]
    pub app_handle: Option<tauri::AppHandle>,
    #[serde(skip)]
    pub collab_room_id: Option<String>,
}

/// 单个模型的供应商路由（跨供应商支持）：该模型实际所属供应商的上游端点与 key。
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct ModelRoute {
    pub base_url: String,
    pub api_key: String,
    /// 该模型所属供应商的自定义上游请求头（未配置则为空）。
    #[serde(default)]
    pub headers: Vec<UpstreamHeader>,
    /// 该模型所属供应商端点「要不要补 `/v1`」（None = 自动）。
    #[serde(default)]
    pub include_v1: Option<bool>,
    /// 用户显式声明的「该模型是否支持图片输入」（None = 自动）。
    ///
    /// 与应用层聚合候选的 supports_image 使用同一配置含义：
    /// 聚合候选与代理路由都从这里取「显式声明」，优先级高于注册表启发式
    /// （三态判定见 [`super::optimizers::resolve_image_input_capability`]）。
    #[serde(default)]
    pub supports_image: Option<bool>,
}

/// 供应商自定义上游请求头（有序键值对）。
///
/// 抄自 CodexPlusPlus ea0ac5d（issue #1685）：有些网关除 API Key 外还要求自定义头
/// （如 `X-Request-Id`、厂商标识、绕过 CDN 的鉴权头）。有序列表而非 map，
/// 便于前端做「可增删的键值行」编辑；校验与注入规则见 [`super::headers`]。
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct UpstreamHeader {
    pub key: String,
    pub value: String,
}

/// 默认的模型目录路径（OpenAI 惯例）
fn default_models_path() -> String {
    "/models".to_string()
}

impl Default for ProxyConfig {
    fn default() -> Self {
        Self {
            listen_address: "127.0.0.1".to_string(),
            listen_port: crate::commands::foundation::defaults::ports::AI_PROXY,
            source: String::new(),
            auth_token: String::new(),
            // 安全默认：无显式声明一律要求鉴权。
            allow_unauthenticated: false,
            inbound_protocols: vec!["openai".to_string()],
            outbound_protocol: "openai".to_string(),
            conversion_mode: "none".to_string(),
            upstream_api_key: String::new(),
            upstream_base_url: "https://api.openai.com/v1".to_string(),
            fallback_base_url: String::new(),
            fallback_api_key: String::new(),
            channel_check_alt_base_url: None,
            model_routes: HashMap::new(),
            upstream_headers: Vec::new(),
            upstream_include_v1: None,
            upstream_is_aggregate: false,
            models_path: default_models_path(),
            models_filter_non_chat: false,
            force_upstream_stream: false,
            single_retry: false,
            stream_truncation_guard: true,
            reasoning_as_content: true,
            workbuddy_session_headers: false,
            target_model: "gpt-4o".to_string(),
            timeout_secs: 300,
            model_aliases: HashMap::new(),
            default_model: None,
            tool_id: String::new(),
            provider_id: String::new(),
            rectifier_enabled: true,
            rectifier_thinking_signature: true,
            rectifier_thinking_budget: true,
            rectifier_media_fallback: true,
            rectifier_media_heuristic: true,
            rectifier_protocol_mismatch: true,
            rectifier_tool_enum_type: true,
            rectifier_toolcall_dialect: true,
            optimizer_enabled: true,
            optimizer_cache_injection: true,
            optimizer_thinking: true,
            optimizer_deepseek: true,
            app_handle: None,
            collab_room_id: None,
        }
    }
}

/// 根据入站/出站协议推导转换模式字符串
pub fn derive_conversion_mode(inbound: &str, outbound: &str) -> String {
    if inbound == outbound {
        "none".to_string()
    } else {
        match (inbound, outbound) {
            ("anthropic", "openai") => "a2o".to_string(),
            ("openai", "anthropic") => "o2a".to_string(),
            ("anthropic", "google") => "a2g".to_string(),
            ("google", "anthropic") => "g2a".to_string(),
            ("openai", "google") => "o2g".to_string(),
            ("google", "openai") => "g2o".to_string(),
            _ => format!("{}_{}", inbound, outbound),
        }
    }
}
