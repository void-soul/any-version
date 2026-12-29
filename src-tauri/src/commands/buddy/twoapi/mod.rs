//! 2API：把 Buddy 的 WorkBuddy 登录态转成本地 OpenAI / Anthropic 兼容 API。
//!
//! 架构见 `docs/plans/2026-10-03-2api-rust-service-design.md`：
//! 协议转换复用 `crate::proxy`（axum + Anthropic/OpenAI/Responses 转换），
//! 本模块只负责「Buddy 凭据 → 上游鉴权头」与生命周期。
//!
//! **为什么内嵌而不是拉起 Python 服务**：原实现（workbuddy2api）取 at-rest 密钥时
//! 只查默认安装路径，本机 WorkBuddy 装在 `D:\sim-tool\WorkBuddy` → 密钥取不到 →
//! 所有对话请求 500，而 `/docs`、`/health`、`/v1/models` 全 200，极难定位。
//! 内嵌后密钥获取、账号切换、错误呈现都在我们自己的代码里，可测可控。

pub(crate) mod atrest;
pub(crate) mod credentials;
pub(crate) mod headers;
pub(crate) mod keepalive_window;
pub(crate) mod outbound_ua;
pub(crate) mod risk_guard;
pub(crate) mod upstream;
mod refresh;
mod token;

use crate::proxy::types::ProxyConfig;
use super::models::BuddyPlatform;
use super::store;

/// 面板展示账号名：Kira Buddy 账号备注优先，否则用登录态里的昵称 > 邮箱 > uid。
fn account_display(account: &credentials::Account) -> String {
    let accounts = store::list_accounts(BuddyPlatform::Workbuddy);
    let remarks = store::load_account_remarks(BuddyPlatform::Workbuddy).unwrap_or_default();
    account_display_with(account, &accounts, &remarks)
}

fn account_display_with(
    account: &credentials::Account,
    accounts: &[super::models::BuddyAccount],
    remarks: &std::collections::BTreeMap<String, String>,
) -> String {
    let remark = accounts
        .iter()
        .find(|item| {
            item.uid
                .as_deref()
                .is_some_and(|uid| !uid.is_empty() && uid == account.uid)
                || (!account.email.trim().is_empty()
                    && item.email.trim().eq_ignore_ascii_case(account.email.trim()))
        })
        .and_then(|item| remarks.get(&item.id))
        .map(|value| value.trim())
        .filter(|value| !value.is_empty());
    remark
        .map(str::to_string)
        .unwrap_or_else(|| account.display_name())
}

/// 启动前自检的一项结果
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckResult {
    pub id: String,
    pub label: String,
    pub ok: bool,
    pub detail: String,
}

/// 自检报告：三项全过才允许启动
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreflightReport {
    pub ok: bool,
    pub checks: Vec<CheckResult>,
    /// 失败项的可读原因（可直接展示给用户）
    pub message: String,
}

/// 自检输入：把"真实采集"与"判定逻辑"分开，便于对判定逻辑写单测
pub struct PreflightInputs {
    /// at-rest 密钥能否拿到
    pub key: Result<String, String>,
    /// 当前登录态能否解析出账号
    pub account: Result<credentials::Account, String>,
    /// 后端模型目录能否拉到（用模型数表示）
    pub catalog: Result<usize, String>,
}

/// 纯判定：任一失败即整体失败，message 汇总所有失败原因
pub fn run_preflight(inputs: &PreflightInputs) -> PreflightReport {
    let mut checks = Vec::new();

    let key_detail = match &inputs.key {
        Ok(secret) => format!("已获取（{} 字符）", secret.len()),
        Err(e) => format!("获取失败：{e}"),
    };
    checks.push(CheckResult {
        id: "key".into(),
        label: "WorkBuddy 密钥".into(),
        ok: inputs.key.is_ok(),
        detail: key_detail,
    });

    let account_detail = match &inputs.account {
        Ok(a) => format!("{} · token {} 字符", account_display(a), a.access_token.len()),
        Err(e) => format!("解析失败：{e}"),
    };
    checks.push(CheckResult {
        id: "account".into(),
        label: "登录态".into(),
        ok: inputs.account.is_ok(),
        detail: account_detail,
    });

    let catalog_detail = match &inputs.catalog {
        Ok(n) if *n > 0 => format!("后端可达 · {n} 个模型"),
        Ok(_) => "后端可达但模型列表为空".to_string(),
        Err(e) => format!("后端不可达：{e}"),
    };
    checks.push(CheckResult {
        id: "catalog".into(),
        label: "后端".into(),
        ok: matches!(&inputs.catalog, Ok(n) if *n > 0),
        detail: catalog_detail,
    });

    let failures: Vec<String> = checks
        .iter()
        .filter(|c| !c.ok)
        .map(|c| format!("{}：{}", c.label, c.detail))
        .collect();
    PreflightReport {
        ok: failures.is_empty(),
        message: if failures.is_empty() {
            String::new()
        } else {
            format!("启动前置检查未通过 —— {}", failures.join("；"))
        },
        checks,
    }
}

/// 组装指向 WorkBuddy 后端的代理配置。
///
/// 协议转换、入站路由、SSE 整形全部复用 `crate::proxy`，这里只换两样：
/// 上游地址与鉴权头。`upstream_api_key` 留空 —— 鉴权由 `upstream_headers` 里的
/// `Authorization` 承担，`proxy` 的 `has_authorization` 会因此跳过 provider key 注入。
///
/// 2026-12-22 风控收紧后的收敛：
/// - 入站必须携带 `auth_token`（`allow_unauthenticated = false`）；
/// - 停用渠道校验兜底（`/console` 换路径 + system→user 抢救），风控错误原样透传；
/// - 停用改写请求体/追加上游调用的优化器与反应式整流，每请求最多一次兜底重试。
pub fn build_proxy_config(
    port: u16,
    account: &credentials::Account,
    auth_token: &str,
) -> ProxyConfig {
    let mut cfg = ProxyConfig::default();
    cfg.listen_address = "127.0.0.1".to_string();
    cfg.listen_port = port;
    // 两种入站都注册：Claude Code / Cline 走 anthropic，其余走 openai
    cfg.inbound_protocols = vec!["anthropic".to_string(), "openai".to_string()];
    cfg.outbound_protocol = "openai".to_string();
    cfg.upstream_base_url = format!("{}/v2", upstream::BACKEND_BASE);
    cfg.upstream_api_key = String::new();
    // WorkBuddy 后端的版本号是 /v2，不是 /v1。`resolve_url` 的 include_v1 自动模式
    // 判「结尾不是 /v1 就补 /v1」，会拼出 /v2/v1/chat/completions → 上游 404。
    // 所以显式关掉：让它按 base 直接拼 chat/completions。
    cfg.upstream_include_v1 = Some(false);
    // 模型目录不在 OpenAI 惯例的 /models 上：后端是 /v2/enterprises/personal/models。
    // 这是客户端 UI 用的同一份数据，只有它跟得上新模型（space-bunny 等）。
    cfg.models_path = "/enterprises/personal/models".to_string();
    // 后端目录里混着图像模型（hunyuan-image-alpha 等），不滤的话客户端会枚举到
    // 却调不通（上游对图像模型走 vclm，直接 400）。规则与 preflight 共用 is_chat_model。
    cfg.models_filter_non_chat = true;
    // 渠道校验兜底默认关闭：上游正在收紧反代识别，/console 换路径与
    // system→user 搬运抢救（D2/D22）只会把风控信号拖成多次命中，原样透传更安全。
    cfg.channel_check_alt_base_url = None;
    // 会话头族：后端按头识别「同一会话」，缺了就等于每个请求都是匿名一次性会话
    //（参考侧称这会把被灰度的账号判死刑）。只补头，不往 body 塞 conversationId。
    cfg.workbuddy_session_headers = true;
    cfg.timeout_secs = 600;
    cfg.upstream_headers = workbuddy_headers(account);
    // WorkBuddy 后端只收流式：非流式请求会被拒（Non-stream chat request is currently
    // not supported）。所以对上游一律发流式，客户端要非流式时代理侧聚合 SSE 再回 JSON。
    cfg.force_upstream_stream = true;
    // 请求日志来源标识：2API 服务（Buddy/2API 面板按它过滤展示）
    cfg.source = "2api".to_string();
    // 入站令牌：客户端必须携带；首次使用时生成并落盘（见 `token` 模块）。
    cfg.auth_token = auth_token.to_string();
    cfg.allow_unauthenticated = false;
    // 收敛重试与请求体改写：优化器、反应式整流与媒体预判全部停用，
    // 只保留不追加上游调用的纯增量修正（enum schema）与响应侧方言解析。
    cfg.single_retry = true;
    cfg.optimizer_enabled = false;
    cfg.rectifier_thinking_budget = false;
    cfg.rectifier_thinking_signature = false;
    cfg.rectifier_media_fallback = false;
    cfg.rectifier_media_heuristic = false;
    cfg.rectifier_protocol_mismatch = false;
    // 用量记账的两个维度：不填的话代理层记进空 tool_id，跟其它 AI 调用混成一团、
    // 在用量面板里看不出 2API 花了多少。填了之后请求数 / 成功失败 / token / 缓存 /
    // 耗时都会按 `buddy2api` 归档，2API 面板与 AI 用量面板都能直接查。
    cfg.tool_id = crate::commands::ai::usage::tool_ids::BUDDY2API.to_string();
    cfg.provider_id = "workbuddy".to_string();
    cfg
}

/// WorkBuddy 后端的出站请求头（5 鉴权头 + UA 族）—— 实现在 [`headers`]，这里只做再导出：
/// 聊天、预检、账号热更新三处共用同一份。
pub use headers::workbuddy_headers;

#[cfg(test)]
mod config_tests;

/// 2API 运行状态（前端面板直接渲染）
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TwoApiStatus {
    /// stopped | starting | running | failed
    pub phase: String,
    pub port: u16,
    pub started_at_ms: Option<u64>,
    pub last_error: Option<String>,
    /// 当前注入的账号 uid（账号联动的可见性）
    pub account: Option<String>,
    pub model_count: usize,
    /// 入站访问令牌（客户端作为 API Key / Authorization Bearer 携带）
    pub token: String,
    /// 风控熔断：是否暂停中
    pub paused: bool,
    pub paused_until_ms: Option<u64>,
    pub pause_reason: Option<String>,
    pub pause_count: u32,
    /// 暂停中给用户 / 调用方看的完整说明
    pub pause_message: Option<String>,
}

impl Default for TwoApiStatus {
    fn default() -> Self {
        Self {
            phase: "stopped".to_string(),
            port: DEFAULT_PORT,
            started_at_ms: None,
            last_error: None,
            account: None,
            model_count: 0,
            token: String::new(),
            paused: false,
            paused_until_ms: None,
            pause_reason: None,
            pause_count: 0,
            pause_message: None,
        }
    }
}

use std::sync::LazyLock;
use std::sync::Mutex;

static STATUS: LazyLock<Mutex<TwoApiStatus>> =
    LazyLock::new(|| Mutex::new(TwoApiStatus::default()));

fn status() -> TwoApiStatus {
    STATUS.lock().map(|s| s.clone()).unwrap_or_else(|_| TwoApiStatus::default())
}

/// 面板/命令返回的状态快照：在原始运行状态上叠加访问令牌与风控熔断字段。
fn status_snapshot() -> TwoApiStatus {
    let mut snapshot = status();
    if snapshot.token.is_empty() {
        match token::ensure_and_sync() {
            Ok(value) => {
                set_status(|s| s.token = value.clone());
                snapshot.token = value;
            }
            Err(error) => eprintln!("[2api] 访问令牌初始化失败：{error}"),
        }
    }
    let risk = risk_guard::snapshot();
    snapshot.paused = risk.paused;
    snapshot.paused_until_ms = risk.paused_until_ms;
    snapshot.pause_reason = risk.pause_reason;
    snapshot.pause_count = risk.pause_count;
    snapshot.pause_message = risk_guard::pause_message();
    snapshot
}

fn set_status(f: impl FnOnce(&mut TwoApiStatus)) {
    if let Ok(mut s) = STATUS.lock() {
        f(&mut s);
    }
}

/// 凭据状态机单例（首次使用时初始化，at-rest 密钥只取一次）
static CREDENTIALS: LazyLock<Mutex<Option<std::sync::Arc<credentials::Credentials>>>> =
    LazyLock::new(|| Mutex::new(None));

fn credentials_instance() -> Result<std::sync::Arc<credentials::Credentials>, String> {
    let mut guard = CREDENTIALS
        .lock()
        .map_err(|_| "凭据锁已中毒".to_string())?;
    if let Some(c) = guard.as_ref() {
        return Ok(c.clone());
    }
    let secret = atrest::fetch_key_payload().and_then(|p| atrest::extract_secret(&p))?;
    let path = credentials::find_auth_file()
        .ok_or_else(|| "未找到 WorkBuddy 登录态文件（workbuddy-desktop.info）".to_string())?;
    let creds = std::sync::Arc::new(credentials::Credentials::new(path, secret));
    *guard = Some(creds.clone());
    Ok(creds)
}

/// 2API 默认监听端口（避开 Free Router 的 8787，与原 Python 服务一致）
pub const DEFAULT_PORT: u16 = 8788;

/// 自启用的服务 id（写进 `config.auto_start_services`）
pub const AUTOSTART_ID: &str = "buddy2api";

// ─── Tauri 命令 ───

/// 当前状态（面板轮询用）
#[tauri::command]
pub fn buddy2api_status() -> TwoApiStatus {
    status_snapshot()
}

/// 2API 的请求日志（面板轮询展示；只返回来源为 `2api` 的，AI 工具代理日志不混入）。
#[tauri::command]
pub fn buddy2api_request_logs() -> Vec<crate::proxy::server::RequestLogEntry> {
    crate::proxy::server::get_request_logs("2api")
}

/// 清空请求日志缓冲（面板「清空」按钮）。
#[tauri::command]
pub fn buddy2api_clear_request_logs() {
    crate::proxy::server::clear_request_logs();
}

/// 启动前置检查：密钥 / 登录态 / 后端。三项全过才允许启动。
#[tauri::command]
pub async fn buddy2api_preflight() -> Result<PreflightReport, String> {
    let key = atrest::fetch_key_payload().and_then(|p| atrest::extract_secret(&p));
    let account = match credentials_instance() {
        Ok(c) => c.current(),
        Err(e) => Err(e),
    };
    let catalog = match (&account, &key) {
        (Ok(a), Ok(_)) => fetch_catalog_count(a).await,
        _ => Err("密钥或登录态不可用，已跳过后端探测".to_string()),
    };
    // 把最近一次探测到的模型数记进状态，供面板展示
    if let Ok(n) = &catalog {
        set_status(|s| s.model_count = *n);
    }
    Ok(run_preflight(&PreflightInputs { key, account, catalog }))
}

/// 拉后端模型目录并返回条数（自检第三项）
async fn fetch_catalog_count(account: &credentials::Account) -> Result<usize, String> {
    use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
    let url = format!("{}{}", upstream::BACKEND_BASE, upstream::BACKEND_MODELS_PATH);
    let mut map = HeaderMap::new();
    for h in workbuddy_headers(account) {
        let name: HeaderName = h
            .key
            .parse()
            .map_err(|_| format!("非法请求头名：{}", h.key))?;
        let value: HeaderValue = h
            .value
            .parse()
            .map_err(|_| format!("请求头 {} 的值非法", h.key))?;
        map.insert(name, value);
    }
    let resp = reqwest::Client::new()
        .get(&url)
        .headers(map)
        .timeout(std::time::Duration::from_secs(20))
        .send()
        .await
        .map_err(|e| format!("网络失败：{e}"))?;
    if !resp.status().is_success() {
        return Err(format!("后端返回 HTTP {}", resp.status().as_u16()));
    }
    let payload: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| format!("响应不是合法 JSON：{e}"))?;
    Ok(upstream::parse_catalog(&payload).len())
}

/// 运行中的服务任务（停止时 abort，socket 随之释放）
static SERVER_TASK: LazyLock<Mutex<Option<tokio::task::AbortHandle>>> =
    LazyLock::new(|| Mutex::new(None));

/// 启动 2API：**先自检，不过就不监听**。
///
/// 宁可"起不来且给出可读原因"，也不要"起来了但所有对话 500" ——
/// 那正是 2026-10-03 那个故障最难发现的原因（/health 等旁路全绿）。
#[tauri::command]
pub async fn buddy2api_start(port: Option<u16>) -> Result<TwoApiStatus, String> {
    crate::runtime_tasks::require_enabled("buddy")?;
    let port = port.unwrap_or_else(configured_port);
    if status().phase == "running" {
        return Ok(status_snapshot());
    }
    let report = buddy2api_preflight().await?;
    if !report.ok {
        set_status(|s| {
            s.phase = "failed".to_string();
            s.last_error = Some(report.message.clone());
        });
        return Err(report.message);
    }
    let creds = credentials_instance()?;
    // 启动即保证 token 有效：临近过期就顺手刷新并写回（写回受 mtime 保护，
    // 期间若 Buddy 切号则只更新内存、不覆盖用户的切换）
    let account = creds.ensure_fresh().await?;
    let auth_token = token::ensure_and_sync()?;
    let cfg = build_proxy_config(port, &account, &auth_token);
    risk_guard::reset_for_session(&account.uid);
    set_status(|s| {
        s.phase = "starting".to_string();
        s.port = port;
        s.last_error = None;
        s.account = Some(account_display(&account));
        s.token = auth_token;
    });

    let handle = crate::runtime_tasks::spawn_owned("buddy","2api-server",async move {
        if let Err(e) = crate::proxy::server::start_proxy_server(cfg).await {
            eprintln!("[2api] 服务退出：{e}");
            set_status(|s| {
                s.phase = "failed".to_string();
                s.last_error = Some(e);
            });
        }
    }).ok_or("2API已在运行或模块已禁用")?;
    if let Ok(mut guard) = SERVER_TASK.lock() {
        *guard = Some(handle);
    }
    set_status(|s| {
        s.phase = "running".to_string();
        s.started_at_ms = Some(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0),
        );
    });
    // 巡查只在服务运行期间有意义：它热更新的就是这份运行中的配置。
    // 客户端里切号（不会通知我们）与 token 过期，都靠它兜住。
    start_credentials_watcher(creds, (account.uid.clone(), account.access_token.clone()));
    Ok(status_snapshot())
}

/// 停止 2API
#[tauri::command]
pub fn buddy2api_stop() -> Result<TwoApiStatus, String> {
    if let Ok(mut guard) = SERVER_TASK.lock() {
        if let Some(handle) = guard.take() {
            handle.abort();
        }
    }
    if let Ok(mut guard) = WATCHER_TASK.lock() {
        if let Some(handle) = guard.take() {
            handle.abort();
        }
    }
    let port = status().port;
    crate::proxy::server::unregister_running(port);
    risk_guard::reset();
    set_status(|s| {
        s.phase = "stopped".to_string();
        s.started_at_ms = None;
    });
    Ok(status_snapshot())
}

// ─── 账号联动 ───

/// 把某账号的鉴权头热更新到运行中的服务实例。
///
/// 返回 false 表示服务当前没在跑（尚未启动/已停止）—— 这不算错误，
/// 下次启动时会用最新的凭据组装配置。
pub async fn apply_account_to_running(
    port: u16,
    account: &credentials::Account,
) -> bool {
    // 切换账号清空风控熔断；同一账号刷新 token 保留暂停，避免刷新绕过冷却。
    risk_guard::reset_for_account(&account.uid);
    crate::proxy::server::update_running_config(port, |cfg| {
        cfg.upstream_headers = workbuddy_headers(account);
    })
    .await
}

/// Buddy 面板切号成功后调用：重读登录态并把新鉴权头热更新进服务。
///
/// 同进程调用，不依赖 mtime 轮询，因此没有"切了但还没生效"的窗口。
/// 返回是否真的更新到了运行中的服务。
pub async fn on_account_switched() -> Result<bool, String> {
    let creds = credentials_instance()?;
    creds.reload_from_buddy()?;
    let account = creds.current()?;
    let port = status().port;
    let applied = apply_account_to_running(port, &account).await;
    set_status(|s| {
        s.account = Some(account_display(&account));
        if applied {
            s.last_error = None;
        }
    });
    eprintln!("[2api] 凭据已同步（uid={}，服务{}）", account.uid, if applied { "已热更新" } else { "未在运行" });
    Ok(applied)
}

/// 把「凭据同步失败」记进状态，让面板能看见。
///
/// 只 `eprintln` 等于没报错：服务会继续用旧账号的鉴权头发请求，而旧账号**仍然有效**时
/// 请求一切正常 —— 只是额度和身份记在别人头上，界面上完全看不出来。
pub fn note_sync_error(err: &str) {
    set_status(|s| {
        s.last_error = Some(format!(
            "2API 凭据同步失败：{err}（服务仍保留旧账号凭据，请按提示处理后重新同步账号）"
        ));
    });
}

fn clear_sync_error() {
    set_status(|state| {
        if state.last_error.as_deref().is_some_and(|error| error.starts_with("2API 凭据同步失败：")) {
            state.last_error = None;
        }
    });
}

// ─── 凭据巡查 ───

/// 巡查间隔（ms）。
///
/// 30s 是权衡：最坏情况是切号后半分钟才生效，而 2API 请求本来就走网络，
/// 用户不会盯着这半分钟；再密就是白白 stat 文件。
pub const WATCH_INTERVAL_MS: u64 = 30_000;

/// 巡查任务句柄（停止服务时 abort，避免残留一轮）
static WATCHER_TASK: LazyLock<Mutex<Option<tokio::task::AbortHandle>>> =
    LazyLock::new(|| Mutex::new(None));

/// 巡查的纯判定：这份凭据是否与上次写进服务的那份不同。
///
/// 抽成纯函数是为了能单测 —— 巡查本体要起异步任务、依赖运行中的服务，测不动。
fn identity_changed(previous: Option<&(String, String)>, uid: &str, token: &str) -> bool {
    match previous {
        None => true,
        Some((u, t)) => u != uid || t != token,
    }
}

/// 起凭据巡查：**用户在 WorkBuddy 客户端里自己切号**这条路径靠它兜住。
///
/// 启动时的鉴权头是**快照**进 `ProxyConfig` 的（见 [`buddy2api_start`]），而客户端切号
/// 不会通知我们，也没有人会来调 [`on_account_switched`] —— 不巡查的话服务会一直用旧
/// 账号发请求。`credentials::Credentials::reload_if_changed` 注释里写的"每个请求前调用"
/// 是**不成立的**：proxy 请求路径根本不碰 `Credentials`，那条路径实际上是死的。
///
/// 顺带解决长期运行的 token 过期：`ensure_fresh` 原先只在启动时调一次，
/// 现在每轮都过一遍（临近过期才真发请求）。
///
/// `initial` = 启动时写进服务的那份凭据，避免第一轮就无谓地重写一次。
fn start_credentials_watcher(
    creds: std::sync::Arc<credentials::Credentials>,
    initial: (String, String),
) {
    let mut applied: Option<(String, String)> = Some(initial);
    let Some(handle) = crate::runtime_tasks::spawn_owned("buddy","2api-credentials",async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_millis(WATCH_INTERVAL_MS)).await;
            // ensure_fresh 内部先走 current()（含 reload_if_changed），所以客户端切号
            // 在这一步被读到；写回仍受 mtime 保护，不会覆盖用户刚做的切换。
            let account = match creds.ensure_fresh().await {
                Ok(a) => a,
                Err(e) => {
                    eprintln!("[2api] 巡查：读取/刷新凭据失败：{e}");
                    note_sync_error(&e);
                    continue;
                }
            };
            if !identity_changed(applied.as_ref(), &account.uid, &account.access_token) {
                clear_sync_error();
                continue;
            }
            // 每轮重新取端口：改端口会重启服务，写死启动时的端口会打空
            let updated = apply_account_to_running(status().port, &account).await;
            if !updated {
                // 服务没在跑（或重启中间态）：不记进 applied，下一轮再试
                continue;
            }
            set_status(|s| {
                s.account = Some(account_display(&account));
                s.last_error = None;
            });
            applied = Some((account.uid.clone(), account.access_token.clone()));
            eprintln!("[2api] 巡查：账号已变，鉴权头热更新（uid={}）", account.uid);
        }
    }) else {return;};
    if let Ok(mut guard) = WATCHER_TASK.lock() {
        *guard = Some(handle);
    }
}

#[cfg(test)]
mod runtime_tests;
#[cfg(test)]
mod real_machine_probe;
#[cfg(test)]
mod e2e_tests;
// ─── 端口设置 ───

/// 用户配置的监听端口（默认 8788）
pub fn configured_port() -> u16 {
    let p = crate::commands::config::load_config().twoapi_port;
    if p == 0 { DEFAULT_PORT } else { p }
}

/// 把 AI 模块里指向 2API 的供应商 URL 从旧端口改到新端口，返回改了几条。
///
/// 判定口径：供应商 id 是 workbuddy2api，或 URL 里带旧端口 —— 后者覆盖用户
/// 改过 id / 复制过供应商的情况。只改 URL 中的端口段，其余（路径、协议）原样保留。
fn sync_ai_providers(old: u16, new: u16) -> Result<usize, String> {
    if old == new {
        return Ok(0);
    }
    let mut cfg = crate::commands::ai::config::load_ai_config();
    let old_seg = format!(":{old}");
    let new_seg = format!(":{new}");
    let mut changed = 0usize;
    for p in &mut cfg.providers {
        let urls = [&p.openai_url, &p.anthropic_url, &p.google_url];
        let is_ours = p.id == "workbuddy2api" || urls.iter().any(|u| u.contains(&old_seg));
        if !is_ours {
            continue;
        }
        for u in [&mut p.openai_url, &mut p.anthropic_url, &mut p.google_url] {
            if u.contains(&old_seg) {
                *u = u.replace(&old_seg, &new_seg);
                changed += 1;
            }
        }
    }
    if changed > 0 {
        crate::commands::ai::config::save_ai_config_to_file(&cfg)?;
    }
    Ok(changed)
}

/// 修改 2API 端口：保存配置 + 同步 AI 供应商 URL + 若在运行则按新端口重启。
///
/// 端口被占用时用户的常规出路就是改端口；但 AI 模块里那个指向 2API 的供应商
/// 还写着旧地址，不同步的话换一个供应商就报连接被拒 —— 所以这里一并处理。
#[tauri::command]
pub async fn buddy2api_set_port(port: u16) -> Result<TwoApiStatus, String> {
    if port < 1024 {
        return Err(format!("端口 {port} 太小，请用 1024 以上的端口"));
    }
    if port == 8787 {
        return Err("8787 是 Free Router 的默认端口，请换一个".to_string());
    }
    let old = configured_port();
    if old != port {
        let mut cfg = crate::commands::config::load_config();
        cfg.twoapi_port = port;
        crate::commands::config::save_config(&cfg)?;
    }
    let synced = sync_ai_providers(old, port)?;
    if let Err(error) = token::ensure_and_sync() {
        eprintln!("[2api] 访问令牌同步失败：{error}");
    }
    set_status(|s| s.port = port);

    // 已在运行：换端口必须重启（监听地址变了，无法热切）
    let was_running = status().phase == "running";
    if was_running {
        let _ = buddy2api_stop();
    }
    if was_running {
        return buddy2api_start(Some(port)).await;
    }
    eprintln!("[2api] 端口 {old} → {port}（已同步 {synced} 条 AI 供应商 URL）");
    Ok(status_snapshot())
}
