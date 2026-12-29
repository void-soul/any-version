//! CodeBuddy CLI（cbc）面板的命令层。
//!
//! CLI 账号与 IDE 账号**分开**：账号库在 `codebuddy_cli::accounts`（独立文件），
//! 这里只做「面板动作 → 账号库 / cbc 登录态文件」的编排。
//!
//! 交互与两个 IDE 平台同构：勾选、切换、批量导入/删除。
//! 切号（`buddy_cli_switch_account`）= 写 cbc 全局登录态 + junction 接管会话目录 +
//! 收敛 catalog 里会话行的归属（`codebuddy_cli::sessions`），会话正文零拷贝。
//!
//! 契约来源：cockpit-tools `crates/cockpit-core/src/modules/codebuddy_cli_auth.rs`
//! 与 `src-tauri/src/modules/codebuddy_session_transfer.rs`（提交 `92816404`）。

use std::path::PathBuf;
use std::process::Command;

use super::codebuddy_cli::accounts::{self, CliAccount, SOURCE_IDE, SOURCE_LOCAL, SOURCE_TOKEN};
use super::codebuddy_cli::parse;
use super::codebuddy_cli::sessions;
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
    /// 是否是 cbc 当前登录的账号。
    pub is_current: bool,
    pub created_at: i64,
    pub last_used: i64,
}

/// 切号结果。
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CliSwitchOutcome {
    /// 切到的账号展示名
    pub account_label: String,
    /// 写入的登录态文件路径
    pub auth_file: String,
    /// 归属被改写的会话行数
    pub synced_conversations: usize,
    /// cbc 当前登录账号的 uid
    pub current_uid: Option<String>,
}

/// 批量导入结果。
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CliImportOutcome {
    /// 导入后的账号总数
    pub total: usize,
    /// 本次新建的账号数
    pub added: usize,
    /// 本次覆盖（同一身份）的账号数
    pub updated: usize,
}

impl CliAccountView {
    fn from(account: &CliAccount, current_uid: Option<&str>) -> Self {
        CliAccountView {
            id: account.id.clone(),
            label: account.display_name(),
            email: account.email.clone(),
            uid: account.uid.clone(),
            remark: account.remark.clone(),
            source: account.source.clone(),
            expires_at: account.expires_at,
            domain: account.domain.clone(),
            is_current: matches_current(account, current_uid),
            created_at: account.created_at,
            last_used: account.last_used,
        }
    }
}

/// 账号是不是 cbc 当前登录的那个（uid 优先，其次邮箱）。
fn matches_current(account: &CliAccount, current_uid: Option<&str>) -> bool {
    let Some(current) = current_uid.filter(|value| !value.is_empty()) else {
        return false;
    };
    if let Some(uid) = account.uid.as_deref().filter(|value| !value.is_empty()) {
        return uid == current;
    }
    false
}

/// cbc 当前登录账号的 uid（读全局登录态文件；读不到就是还没登录过）。
fn current_cli_uid() -> Option<String> {
    parse::read_local_cli_auth()
        .ok()
        .and_then(|parsed| parsed.uid)
        .filter(|value| !value.trim().is_empty())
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
    /// cbc 当前登录账号的 uid。
    pub current_uid: Option<String>,
}

/// 列出 CLI 账号库（含全局工作目录与当前账号标记）。
#[tauri::command]
pub fn buddy_cli_list_accounts() -> Result<CliLibraryView, String> {
    let current_uid = current_cli_uid();
    Ok(CliLibraryView {
        accounts: accounts::list_accounts()
            .iter()
            .map(|account| CliAccountView::from(account, current_uid.as_deref()))
            .collect(),
        working_dir: accounts::working_dir(),
        current_uid,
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
    let current_uid = current_cli_uid();
    let (record, keep_existing_remark) = match source.as_str() {
        SOURCE_IDE => {
            let ide_id = ide_account_id
                .filter(|value| !value.trim().is_empty())
                .ok_or("缺少要复制的 CodeBuddy CN 账号")?;
            let ide = store::load_account(BuddyPlatform::CodebuddyCn, &ide_id)
                .ok_or_else(|| format!("CodeBuddy CN 账号不存在: {ide_id}"))?;
            let remark = store::load_account_remarks(BuddyPlatform::CodebuddyCn)
                .ok()
                .and_then(|remarks| remarks.get(&ide_id).cloned());
            let mut record = accounts::account_from_ide(&ide);
            accounts::inherit_ide_remark(&mut record, remark.as_deref());
            (record, true)
        }
        SOURCE_LOCAL => {
            let parsed = parse::read_local_cli_auth()?;
            (accounts::account_from_local(&parsed), false)
        }
        SOURCE_TOKEN => {
            let token = access_token
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty())
                .ok_or("缺少 accessToken")?;
            (
                accounts::account_from_tokens(
                    token,
                    refresh_token
                        .map(|value| value.trim().to_string())
                        .filter(|v| !v.is_empty()),
                    None,
                    label,
                ),
                false,
            )
        }
        other => return Err(format!("未知的 CLI 账号来源: {other}")),
    };
    let saved = if keep_existing_remark {
        accounts::upsert_imported_account(record)?
    } else {
        accounts::upsert_account(record)?
    };
    Ok(CliAccountView::from(&saved, current_uid.as_deref()))
}

/// 从 IDE 平台批量导入账号到 CLI 账号库（IDE 页签勾选后调用）。
///
/// 同一个人（uid 或邮箱相同）只保留一条：已存在就是覆盖凭据，不会多出重复条目。
#[tauri::command]
pub fn buddy_cli_import_accounts(
    platform: String,
    account_ids: Vec<String>,
) -> Result<CliImportOutcome, String> {
    let platform = match platform.as_str() {
        "codebuddy-cn" => BuddyPlatform::CodebuddyCn,
        "workbuddy" => BuddyPlatform::Workbuddy,
        other => return Err(format!("未知的账号平台: {other}")),
    };
    if account_ids.is_empty() {
        return Err("请先勾选要导入的账号".into());
    }
    let remarks = store::load_account_remarks(platform).unwrap_or_default();
    let mut added = 0usize;
    let mut updated = 0usize;
    for account_id in account_ids {
        let Some(source) = store::load_account(platform, &account_id) else {
            continue;
        };
        let mut candidate = accounts::account_from_ide(&source);
        accounts::inherit_ide_remark(&mut candidate, remarks.get(&account_id).map(String::as_str));
        // 判断「新增还是覆盖」用账号库自己的同一人规则，别在这里另写一套。
        let existed = accounts::has_same_identity(&accounts::list_accounts(), &candidate);
        accounts::upsert_imported_account(candidate)?;
        if existed {
            updated += 1;
        } else {
            added += 1;
        }
    }
    Ok(CliImportOutcome {
        total: accounts::list_accounts().len(),
        added,
        updated,
    })
}

/// 改 CLI 账号备注（传空串清除）。
#[tauri::command]
pub fn buddy_cli_update_account(
    account_id: String,
    remark: Option<String>,
) -> Result<CliAccountView, String> {
    let current_uid = current_cli_uid();
    let mut account = accounts::load_account(&account_id)
        .ok_or_else(|| format!("CLI 账号不存在: {account_id}"))?;
    let value = remark.map(|value| value.trim().to_string());
    if value
        .as_ref()
        .map(|value| value.chars().count() > 200)
        .unwrap_or(false)
    {
        return Err("账号备注最多200个字符".into());
    }
    account.remark = value.filter(|value| !value.is_empty());
    let saved = accounts::upsert_account(account)?;
    Ok(CliAccountView::from(&saved, current_uid.as_deref()))
}

/// 删除一个 CLI 账号。
#[tauri::command]
pub fn buddy_cli_delete_account(account_id: String) -> Result<(), String> {
    accounts::delete_account(&account_id)
}

/// 批量删除 CLI 账号。
#[tauri::command]
pub fn buddy_cli_delete_accounts(account_ids: Vec<String>) -> Result<usize, String> {
    if account_ids.is_empty() {
        return Err("请先勾选要删除的账号".into());
    }
    let mut deleted = 0usize;
    for account_id in account_ids {
        if accounts::delete_account(&account_id).is_ok() {
            deleted += 1;
        }
    }
    Ok(deleted)
}

/// 设置启动 cbc 的全局工作目录（传空恢复默认：用户主目录）。
#[tauri::command]
pub fn buddy_cli_set_working_dir(dir: Option<String>) -> Result<Option<String>, String> {
    accounts::set_working_dir(dir)
}

/// 切换 CLI 账号：写 cbc 全局登录态 + junction 接管会话目录 + 收敛会话归属。
///
/// **不做服务端探活**：切号的职责只是把登录态写进目标，账号此刻能不能调通上游是另一回事，
/// 工具不该替用户拦（对齐参考仓 `inject_codebuddy_cn_to_cli`）。
#[tauri::command]
pub fn buddy_cli_switch_account(account_id: String) -> Result<CliSwitchOutcome, String> {
    let account = accounts::load_account(&account_id)
        .ok_or_else(|| format!("CLI 账号不存在: {account_id}"))?;
    // 旧账号的 uid 要在改登录态**之前**读出来：它是会话行归属的来源。
    let previous_uid = current_cli_uid();
    let target_uid = account.uid.clone().filter(|value| !value.trim().is_empty());

    // 受管 home = 指向用户真实 CLI 家目录的 junction：会话正文零拷贝，
    // 我们只是多了一条受控路径（换机/迁盘时可重建）。
    let managed = sessions::ensure_managed_home()?;
    let catalog = sessions::catalog_path(&managed);

    // 先留退路再动用户的库：备份失败就整个中止，不能在无退路的情况下改会话归属。
    if previous_uid.is_some() && target_uid.is_some() {
        sessions::backup_catalog_once(&catalog)?;
    }

    let buddy_account = accounts::to_buddy_account(&account);
    let auth_file = super::codebuddy_cli::write_account_to_cli_auth_file(&buddy_account)?;

    let mut synced = 0usize;
    if let (Some(previous), Some(target)) = (previous_uid.as_deref(), target_uid.as_deref()) {
        synced = sessions::remap_catalog_user_id(&catalog, previous, target)?;
    }

    accounts::touch_account(&account_id);
    Ok(CliSwitchOutcome {
        account_label: account.display_name(),
        auth_file: auth_file.to_string_lossy().to_string(),
        synced_conversations: synced,
        current_uid: target_uid.or(previous_uid),
    })
}

/// 检测本机是否安装了 CodeBuddy CLI。
#[tauri::command]
pub fn buddy_cli_available() -> Result<bool, String> {
    Ok(find_cli().is_some())
}

/// 以当前账号启动 cbc。
///
/// 登录态走环境变量（`CODEBUDDY_AUTH_TOKEN`），只影响这次进程；会话目录走受管 home
/// （junction → 用户真实 CLI 家目录），所以打开就是最新的会话。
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

    let managed = sessions::ensure_managed_home()?;

    let mut command = Command::new(&binary);
    command
        .current_dir(&dir)
        .env("CODEBUDDY_CONFIG_DIR", &managed)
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
