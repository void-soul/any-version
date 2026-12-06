//! CodeBuddy CLI（cbc）相关的 Tauri 命令。
//!
//! 与账号库命令分开：CLI 不是第三个平台账号库（`BuddyPlatform` 仍只有 workbuddy /
//! codebuddy-cn），它只是「把已有账号写进 cbc 的登录态」+「按账号启动 cbc」的入口。
//!
//! 契约来源：cockpit-tools `crates/cockpit-core/src/modules/codebuddy_cli_auth.rs`
//! 与 `src-tauri/src/modules/codebuddy_cli.rs`（提交 `92816404`）。

use std::path::PathBuf;
use std::process::Command;

use super::models::BuddyPlatform;
use super::store;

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

/// CodeBuddy CLI 的按账号独立配置目录（`CODEBUDDY_CONFIG_DIR` 的落点）。
///
/// 放在 Buddy 数据根下，与账号库同源：换机只需搬这一个目录，多账号并行的
/// CLI 会话/配置就都跟着走了。
fn cli_profiles_dir() -> Result<PathBuf, String> {
    let dir = crate::commands::foundation::get_data_dir()
        .join("buddy")
        .join("codebuddy_cli_profiles");
    if !dir.exists() {
        std::fs::create_dir_all(&dir)
            .map_err(|error| format!("创建 CodeBuddy CLI 配置目录失败: {error}"))?;
    }
    Ok(dir)
}

/// 账号展示名：优先 email，其次 nickname，最后 id（导入账号 email 常为空）。
fn account_label(account: &super::models::BuddyAccount) -> String {
    if !account.email.trim().is_empty() {
        return account.email.clone();
    }
    account
        .nickname
        .clone()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| account.id.clone())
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

/// 把账号登录态写入 cbc 的全局登录态文件。
///
/// **不做服务端探活**：注入的职责只是把登录态写进目标，账号此刻能不能调通上游是另一回事，
/// 工具不该替用户拦（对齐参考仓 `inject_codebuddy_cn_to_cli`）。
#[tauri::command]
pub fn buddy_inject_account_to_cli(account_id: String) -> Result<CliInjectOutcome, String> {
    let platform = BuddyPlatform::CodebuddyCn;
    let account = store::load_account(platform, &account_id)
        .ok_or_else(|| format!("账号不存在: {account_id}"))?;
    let auth_file = super::codebuddy_cli::write_account_to_cli_auth_file(&account)?;
    Ok(CliInjectOutcome {
        auth_file: auth_file.to_string_lossy().to_string(),
        account_label: account_label(&account),
        cli_installed: find_cli().is_some(),
    })
}

/// 检测本机是否安装了 CodeBuddy CLI。
#[tauri::command]
pub fn buddy_cli_available() -> Result<bool, String> {
    Ok(find_cli().is_some())
}

/// 按账号启动 cbc：注入 token + 独立 config 目录，实现「多账号并行」的效果。
///
/// 与「注入全局登录态」是两套机制：
/// - 注入写的是**全局**登录态文件，本机所有 cbc 进程共用；
/// - 启动走**环境变量**（`CODEBUDDY_AUTH_TOKEN` + `CODEBUDDY_CONFIG_DIR`），只影响这次进程，
///   可以和全局登录态并存，用来同时开多个账号。
#[tauri::command]
pub fn buddy_launch_cli(
    account_id: String,
    working_dir: Option<String>,
) -> Result<String, String> {
    let platform = BuddyPlatform::CodebuddyCn;
    let account = store::load_account(platform, &account_id)
        .ok_or_else(|| format!("账号不存在: {account_id}"))?;
    if account.access_token.trim().is_empty() {
        return Err("账号缺少访问令牌，无法启动 CodeBuddy CLI".into());
    }
    let binary = find_cli().ok_or_else(|| {
        "未找到 CodeBuddy CLI，请先按官方指南安装（https://www.codebuddy.cn/docs/cli/installation）"
            .to_string()
    })?;

    let dir = match working_dir.as_deref().map(str::trim).filter(|d| !d.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => dirs::home_dir().ok_or("无法定位用户主目录")?,
    };
    if !dir.is_absolute() || !dir.is_dir() {
        return Err("工作目录不存在或不是绝对路径".into());
    }

    // 每个账号一个独立 config 目录：会话/配置互不干扰。
    let profile = cli_profiles_dir()?.join(&account.id);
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

    Ok(format!(
        "已以账号 {} 启动 CodeBuddy CLI（工作目录 {}）",
        account_label(&account),
        dir.display()
    ))
}
