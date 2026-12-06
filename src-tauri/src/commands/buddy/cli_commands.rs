//! CodeBuddy CLI（cbc）面板的命令层。
//!
//! CLI 账号与 IDE 账号**分开**：账号库在 `codebuddy_cli::accounts`（独立文件），
//! 这里只做「面板动作 → 账号库 / cbc 登录态文件」的编排。
//!
//! 与账号库命令分开的原因同 CLI 本身：CLI 不是第三个平台账号库
//! （`BuddyPlatform` 仍只有 workbuddy / codebuddy-cn），它只是「把某个账号写进
//! cbc 的登录态」+「按某个账号启动 cbc」的入口。
//!
//! 契约来源：cockpit-tools `crates/cockpit-core/src/modules/codebuddy_cli_auth.rs`
//! 与 `src-tauri/src/modules/codebuddy_cli.rs`（提交 `92816404`）。

use std::path::PathBuf;
use std::process::Command;

use super::codebuddy_cli::accounts::{
    self, CliAccount, SOURCE_IDE, SOURCE_LOCAL, SOURCE_TOKEN,
};
use super::codebuddy_cli::parse;
use super::models::BuddyPlatform;
use super::store;

/// 面板用的账号视图（令牌不外传：注入与启动都在后端完成）。
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CliAccountView {
    pub id: String,
    pub label: String,
    pub email: String,
    pub uid: Option<String>,
    pub remark: Option<String>,
    /// 来源：local / ide / token
    pub source: String,
    pub expires_at: Option<i64>,
    pub domain: Option<String>,
    pub created_at: i64,
    pub last_used: i64,
}

/// 注入结果（结构化返回，前端按字段渲染文案）。
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CliInjectOutcome {
    /// 写入的登录态文件路径
    pub auth_file: String,
    /// 账号展示名
    pub account_label: String,
    /// 是否检测到本机已安装 cbc
    pub cli_installed: bool,
}

impl CliAccountView {
    fn from(account: &CliAccount) -> Self {
        CliAccountView {
            id: account.id.clone(),
            label: account.display_name(),            email: account.email.clone(),
            uid: account.uid.clone(),
            remark: account.remark.clone(),
            source: account.source.clone(),
            expires_at: account.expires_at,
            domain: account.domain.clone(),
            created_at: account.created_at,
            last_used: account.last_used,
        }
    }
}

/// cbc 可执行文件名候选（对齐参考仓 `codebuddy_cli.rs::detect_cli`）。
#[cfg(target_os = "windows")]
const CLI_BINARY_NAMES: &[&str] = &[
    "codebuddy.exe",
    "codebuddy.cmd",
    "codebuddy-code.cmd",
    "cbc.exe",
    "cbc.cmd",
];
#[cfg(not(target_os = "windows"))]
const CLI_BINARY_NAMES: &[&str] = &["codebuddy", "codebuddy-code", "cbc"];

/// 探测 cbc 可执行文件路径。
///
/// 覆盖官方安装位置与用户级安装目录；找不到返回 None（前端据此提示先安装 CLI）。
/// 找不到不影响「注入登录态」——注入只写文件，cbc 装没装都能写。
pub fn find_cli() -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(home) = dirs::home_dir() {
        dirs.push(home.join(".local").join("bin"));
        dirs.push(home.join(".codebuddy").join("bin"));
    }
    #[cfg(target_os = "windows")]
    if let Some(local_app_data) = dirs::data_local_dir() {
        dirs.push(local_app_data.join("codebuddy").join("bin"));
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    dirs.push(PathBuf::from("/usr/local/bin"));

    // PATH 上的同名可执行文件
    if let Some(path) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&path));
    }

    dirs.into_iter()
        .filter(|dir| dir.is_absolute())
        .flat_map(|dir| CLI_BINARY_NAMES.iter().map(move |name| dir.join(name)))
        .find(|candidate| candidate.is_file())
}

/// CLI 账号库面板的一次性读取结果。
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CliLibraryView {
    pub accounts: Vec<CliAccountView>,
    /// 启动 cbc 的全局工作目录（未设置时为 null → 用用户主目录）。
    pub working_dir: Option<String>,
}

/// 列出 CLI 账号库（含全局工作目录）。
#[tauri::command]
pub fn buddy_cli_list_accounts() -> Result<CliLibraryView, String> {
    Ok(CliLibraryView {
        accounts: accounts::list_accounts()
            .iter()
            .map(CliAccountView::from)
            .collect(),
        working_dir: accounts::working_dir(),
    })
}

/// 新增一个 CLI 账号。
///
/// 三种来源：
/// - `ide`：从 CodeBuddy CN 账号复制一份凭据快照（两边恰好同一个账号时最省事）；
/// - `local`：从本机 cbc 当前的登录态导入（CLI 侧自己的账号，正解）；
/// - `token`：手动粘贴 accessToken（可带 refreshToken）。
#[tauri::command]
pub fn buddy_cli_add_account(
    source: String,
    ide_account_id: Option<String>,
    access_token: Option<String>,
    refresh_token: Option<String>,
    label: Option<String>,
) -> Result<CliAccountView, String> {
    let record = match source.as_str() {
        SOURCE_IDE => {
            let ide_id = ide_account_id
                .filter(|value| !value.trim().is_empty())
                .ok_or("缺少要复制的 CodeBuddy CN 账号")?;
            let ide = store::load_account(BuddyPlatform::CodebuddyCn, &ide_id)
                .ok_or_else(|| format!("CodeBuddy CN 账号不存在: {ide_id}"))?;
            accounts::account_from_ide(&ide)
        }
        SOURCE_LOCAL => {
            let parsed = parse::read_local_cli_auth()?;
            accounts::account_from_local(&parsed)
        }
        SOURCE_TOKEN => {
            let token = access_token
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty())
                .ok_or("缺少 accessToken")?;
            accounts::account_from_tokens(
                token,
                refresh_token.map(|value| value.trim().to_string()).filter(|v| !v.is_empty()),
                None,
                label,
            )
        }
        other => return Err(format!("未知的 CLI 账号来源: {other}")),
    };
    let saved = accounts::upsert_account(record)?;
    Ok(CliAccountView::from(&saved))
}

/// 改 CLI 账号备注（传空串清除）。
#[tauri::command]
pub fn buddy_cli_update_account(
    account_id: String,
    remark: Option<String>,
) -> Result<CliAccountView, String> {
    let mut account = accounts::load_account(&account_id)
        .ok_or_else(|| format!("CLI 账号不存在: {account_id}"))?;
    let value = remark.map(|value| value.trim().to_string());
    if value.as_ref().map(|value| value.chars().count() > 200).unwrap_or(false) {
        return Err("账号备注最多200个字符".into());
    }
    account.remark = value.filter(|value| !value.is_empty());
    let saved = accounts::upsert_account(account)?;
    Ok(CliAccountView::from(&saved))
}

/// 删除一个 CLI 账号。
#[tauri::command]
pub fn buddy_cli_delete_account(account_id: String) -> Result<(), String> {
    accounts::delete_account(&account_id)
}

/// 设置启动 cbc 的全局工作目录（传空恢复默认：用户主目录）。
#[tauri::command]
pub fn buddy_cli_set_working_dir(dir: Option<String>) -> Result<Option<String>, String> {
    accounts::set_working_dir(dir)
}

/// 把 CLI 账号写进 cbc 的全局登录态文件。
///
/// **不做服务端探活**：注入的职责只是把登录态写进目标，账号此刻能不能调通上游是另一回事，
/// 工具不该替用户拦（对齐参考仓 `inject_codebuddy_cn_to_cli`）。
#[tauri::command]
pub fn buddy_cli_inject(account_id: String) -> Result<CliInjectOutcome, String> {
    let account = accounts::load_account(&account_id)
        .ok_or_else(|| format!("CLI 账号不存在: {account_id}"))?;
    let buddy_account = accounts::to_buddy_account(&account);
    let auth_file =
        super::codebuddy_cli::write_account_to_cli_auth_file(&buddy_account)?;
    accounts::touch_account(&account_id);
    Ok(CliInjectOutcome {
        auth_file: auth_file.to_string_lossy().to_string(),
        account_label: account.display_name(),
        cli_installed: find_cli().is_some(),
    })
}

/// 检测本机是否安装了 CodeBuddy CLI。
#[tauri::command]
pub fn buddy_cli_available() -> Result<bool, String> {
    Ok(find_cli().is_some())
}

/// 按 CLI 账号启动 cbc：注入 token + 独立 config 目录，实现「多账号并行」。
///
/// 与「注入全局登录态」是两套机制：
/// - 注入写的是**全局**登录态文件，本机所有 cbc 进程共用；
/// - 启动走**环境变量**（`CODEBUDDY_AUTH_TOKEN` + `CODEBUDDY_CONFIG_DIR`），只影响这次进程，
///   可以和全局登录态并存，用来同时开多个账号。
#[tauri::command]
pub fn buddy_cli_launch(account_id: String) -> Result<String, String> {
    let account = accounts::load_account(&account_id)
        .ok_or_else(|| format!("CLI 账号不存在: {account_id}"))?;
    if account.access_token.trim().is_empty() {
        return Err("账号缺少访问令牌，无法启动 CodeBuddy CLI".into());
    }
    let binary = find_cli().ok_or_else(|| {
        "未找到 CodeBuddy CLI，请先按官方指南安装（https://www.codebuddy.cn/docs/cli/installation）"
            .to_string()
    })?;

    // 工作目录：全局配置优先，缺省用用户主目录。
    let dir = match accounts::working_dir() {
        Some(dir) => PathBuf::from(dir),
        None => dirs::home_dir().ok_or("无法定位用户主目录")?,
    };
    if !dir.is_absolute() || !dir.is_dir() {
        return Err("工作目录不存在或不是绝对路径".into());
    }

    // 每个账号一个独立 config 目录：会话/配置互不干扰。
    let profile = accounts::profiles_dir()?.join(&account.id);
    std::fs::create_dir_all(&profile)
        .map_err(|error| format!("创建 CodeBuddy CLI 配置目录失败: {error}"))?;

    let mut command = Command::new(&binary);
    command
        .current_dir(&dir)
        .env("CODEBUDDY_CONFIG_DIR", &profile)
        .env("CODEBUDDY_AUTH_TOKEN", &account.access_token)
        // 官方 CLI 默认走国际环境；国内账号必须显式声明，否则会连错区域。
        .env("CODEBUDDY_INTERNET_ENVIRONMENT", "internal")
        // 清掉可能覆盖账号的外部凭据
        .env_remove("CODEBUDDY_API_KEY")
        .env_remove("CODEBUDDY_BASE_URL")
        .env_remove("CODEBUDDY_CUSTOM_HEADERS")
        .env_remove("CODEBUDDY_AUTH_TOKEN_FILE_DESCRIPTOR")
        .env_remove("CODEBUDDY_AUTH_SESSION_FILE_DESCRIPTOR")
        .env_remove("CODEBUDDY_AUTH_SNAPSHOT_PATH")
        .env_remove("CODEBUDDY_API_KEY_FILE_DESCRIPTOR")
        .env_remove("CODEBUDDY_COPILOT_INTERNET_ENVIRONMENT")
        .stdin(std::process::Stdio::inherit())
        .stdout(std::process::Stdio::inherit())
        .stderr(std::process::Stdio::inherit());

    command
        .spawn()
        .map_err(|error| format!("启动 CodeBuddy CLI 失败: {error}"))?;
    accounts::touch_account(&account_id);

    Ok(format!(
        "已以账号 {} 启动 CodeBuddy CLI（工作目录 {}）",
        account.display_name(),
        dir.display()
    ))
}
