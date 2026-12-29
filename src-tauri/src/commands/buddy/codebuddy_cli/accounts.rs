//! CodeBuddy CLI 的独立账号库。
//!
//! 为什么单独一套：cbc 的登录态是它自己的 `.info` 文件，而 IDE 与 CLI 的账号
//! **不总是同一个** —— CLI 侧不能寄生在 CodeBuddy CN / WorkBuddy 的账号库上，
//! 否则「切号」语义会失真（切 IDE 账号顺带改掉 CLI 账号）。
//!
//! 存储布局（与 IDE 账号库完全分开）：
//! ```text
//! <data>/buddy/codebuddy_cli/accounts.json   账号列表
//! <data>/buddy/codebuddy_cli/config.json     全局配置（启动工作目录）
//! <data>/buddy/codebuddy_cli/profiles/<id>/  每个账号独立的 cbc config 目录
//! ```

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::Digest;

use super::super::models::BuddyAccount;
use super::parse::ParsedCliAuth;

/// CLI 账号的平台标识。
///
/// 注意它**不是** `BuddyPlatform` 的第三个变体：CLI 不是 IDE 平台，
/// 不参与两平台的账号互导，也不受 IDE 切号影响。
pub const CLI_ACCOUNT_PLATFORM: &str = "codebuddy-cli";

/// 账号来源：本机 cbc 登录态导入。
pub const SOURCE_LOCAL: &str = "local";
/// 账号来源：从 CodeBuddy CN 账号复制。
pub const SOURCE_IDE: &str = "ide";
/// 账号来源：手动粘贴 token。
pub const SOURCE_TOKEN: &str = "token";

/// CLI 账号库里的一条记录。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CliAccount {
    pub id: String,
    pub email: String,
    #[serde(default)]
    pub uid: Option<String>,
    #[serde(default)]
    pub nickname: Option<String>,
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: Option<String>,
    #[serde(default)]
    pub token_type: Option<String>,
    #[serde(default)]
    pub expires_at: Option<i64>,
    #[serde(default)]
    pub domain: Option<String>,
    /// cbc 的 sessionState（SSO 会话态）。
    #[serde(default)]
    pub session_state: Option<String>,
    /// 账号备注（CLI 侧自己的，不与 IDE 账号库共享）。
    #[serde(default)]
    pub remark: Option<String>,
    /// 来源标记：local / ide / token。
    pub source: String,
    /// cbc 的 `account` 对象原样保留，注入时用它还原身份字段。
    #[serde(default)]
    pub profile_raw: Option<Value>,
    /// cbc 的 `auth` 对象原样保留，注入时用它还原 sessionState。
    #[serde(default)]
    pub auth_raw: Option<Value>,
    pub created_at: i64,
    pub last_used: i64,
}

impl CliAccount {
    /// 列表展示名：备注 > 昵称 > 邮箱 > id。
    pub fn display_name(&self) -> String {
        self.remark
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
            .or_else(|| {
                self.nickname
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .map(str::to_string)
            })
            .or_else(|| {
                let email = self.email.trim();
                if email.is_empty() {
                    None
                } else {
                    Some(email.to_string())
                }
            })
            .unwrap_or_else(|| self.id.clone())
    }
}

/// CLI 账号库里的一条记录 → 官方账号结构。
///
/// 注入时只用得到令牌、域名和身份字段，这里把 CLI 账号摊平成官方结构，
/// 好让写入侧复用同一套 payload 构造逻辑（`build_cli_auth_json`）。
pub fn to_buddy_account(cli: &CliAccount) -> BuddyAccount {
    BuddyAccount {
        id: cli.id.clone(),
        platform: CLI_ACCOUNT_PLATFORM.to_string(),
        email: cli.email.clone(),
        uid: cli.uid.clone(),
        nickname: cli.nickname.clone(),
        access_token: cli.access_token.clone(),
        refresh_token: cli.refresh_token.clone(),
        token_type: cli.token_type.clone(),
        expires_at: cli.expires_at,
        domain: cli.domain.clone(),
        profile_raw: cli.profile_raw.clone(),
        auth_raw: cli.auth_raw.clone(),
        created_at: cli.created_at,
        last_used: cli.last_used,
        ..Default::default()
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AccountsFile {
    #[serde(default)]
    version: String,
    #[serde(default)]
    accounts: Vec<CliAccount>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConfigFile {
    /// 启动 cbc 的工作目录（全局一个）。
    #[serde(default)]
    working_dir: Option<String>,
}

/// 真实数据根。
fn data_root() -> PathBuf {
    crate::commands::foundation::get_data_dir()
}

/// 账号库根目录（`<数据目录>/buddy/codebuddy_cli`）。
pub fn cli_dir() -> Result<PathBuf, String> {
    Ok(cli_dir_under(&data_root()))
}

fn cli_dir_under(root: &Path) -> PathBuf {
    root.join("buddy").join("codebuddy_cli")
}

/// 每个账号独立的 cbc config 目录根（已废弃：改成切号 + junction 共享会话）。
#[allow(dead_code)]
pub fn profiles_dir() -> Result<PathBuf, String> {
    Ok(cli_dir()?.join("profiles"))
}

fn accounts_path_under(root: &Path) -> PathBuf {
    cli_dir_under(root).join("accounts.json")
}

fn config_path_under(root: &Path) -> PathBuf {
    cli_dir_under(root).join("config.json")
}

fn read_accounts_under(root: &Path) -> Result<AccountsFile, String> {
    let path = accounts_path_under(root);
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(AccountsFile {
                version: "1.0".to_string(),
                accounts: Vec::new(),
            })
        }
        Err(error) => return Err(format!("读取 CodeBuddy CLI 账号库失败: {error}")),
    };
    serde_json::from_slice(&bytes)
        .map_err(|error| format!("CodeBuddy CLI 账号库文件无效，未覆盖原文件: {error}"))
}

fn write_accounts_under(root: &Path, file: &AccountsFile) -> Result<(), String> {
    let content = serde_json::to_string_pretty(file)
        .map_err(|error| format!("序列化 CLI 账号库失败: {error}"))?;
    super::super::store::write_atomic(&accounts_path_under(root), &content)
}

/// 列出全部 CLI 账号（最近使用的在前）。
pub fn list_accounts() -> Vec<CliAccount> {
    list_accounts_under(&data_root())
}

pub fn list_accounts_under(root: &Path) -> Vec<CliAccount> {
    let mut accounts = read_accounts_under(root).unwrap_or_default().accounts;
    accounts.sort_by(|a, b| b.last_used.cmp(&a.last_used));
    accounts
}

/// 取一个 CLI 账号。
pub fn load_account(account_id: &str) -> Option<CliAccount> {
    load_account_under(&data_root(), account_id)
}

pub fn load_account_under(root: &Path, account_id: &str) -> Option<CliAccount> {
    list_accounts_under(root)
        .into_iter()
        .find(|account| account.id == account_id)
}

/// 同一个人只留一条：id 相同、或 uid 相同、或邮箱相同，都算同一个账号。
fn same_identity(left: &CliAccount, right: &CliAccount) -> bool {
    if left.id == right.id {
        return true;
    }
    if let (Some(left), Some(right)) = (left.uid.as_deref(), right.uid.as_deref()) {
        if !left.trim().is_empty() && left == right {
            return true;
        }
    }
    let left_email = left.email.trim();
    let right_email = right.email.trim();
    !left_email.is_empty() && left_email == right_email
}

/// 账号库里是否已经有同一个人（uid 或邮箱相同）。
///
/// 批量导入要用它判断「新增」还是「覆盖」：判断规则必须和写入侧
/// （`upsert_account_under` 里的 `same_identity`）完全一致，否则会出现
/// 「说是新增、实际覆盖」的计数错位。
pub fn has_same_identity(existing: &[CliAccount], candidate: &CliAccount) -> bool {
    existing.iter().any(|item| same_identity(item, candidate))
}

/// 写入（新增或覆盖同一个人）。
pub fn upsert_account(account: CliAccount) -> Result<CliAccount, String> {
    upsert_account_under(&data_root(), account)
}

pub fn upsert_account_under(root: &Path, account: CliAccount) -> Result<CliAccount, String> {
    upsert_account_under_with_policy(root, account, false)
}

/// 导入来源（IDE 复制/批量导入）覆盖同一个人时保留 CLI 侧已有手写备注：
/// 已有备注始终优先，仅当原有备注为空时才采用导入携带的（继承自 IDE 的）备注。
pub fn upsert_imported_account(account: CliAccount) -> Result<CliAccount, String> {
    upsert_imported_account_under(&data_root(), account)
}

pub fn upsert_imported_account_under(
    root: &Path,
    account: CliAccount,
) -> Result<CliAccount, String> {
    upsert_account_under_with_policy(root, account, true)
}

fn upsert_account_under_with_policy(
    root: &Path,
    account: CliAccount,
    keep_existing_remark: bool,
) -> Result<CliAccount, String> {
    let mut file = read_accounts_under(root)?;
    let mut merged = account;
    if let Some(position) = file
        .accounts
        .iter()
        .position(|existing| same_identity(existing, &merged))
    {
        // 覆盖时保留创建时间与备注：备注是用户自己写的手工标注，不该被导入冲掉。
        merged.created_at = file.accounts[position].created_at;
        let existing_remark = file.accounts[position].remark.clone();
        if keep_existing_remark {
            if existing_remark.is_some() {
                merged.remark = existing_remark;
            }
        } else if merged.remark.is_none() {
            merged.remark = existing_remark;
        }
        file.accounts[position] = merged.clone();
    } else {
        file.accounts.push(merged.clone());
    }
    write_accounts_under(root, &file)?;
    Ok(merged)
}

/// 删除一个 CLI 账号。
pub fn delete_account(account_id: &str) -> Result<(), String> {
    delete_account_under(&data_root(), account_id)
}

pub fn delete_account_under(root: &Path, account_id: &str) -> Result<(), String> {
    let mut file = read_accounts_under(root)?;
    let before = file.accounts.len();
    file.accounts.retain(|account| account.id != account_id);
    if file.accounts.len() == before {
        return Err(format!("CLI 账号不存在: {account_id}"));
    }
    write_accounts_under(root, &file)
}

/// 记一次「最近使用」。
pub fn touch_account(account_id: &str) {
    touch_account_under(&data_root(), account_id);
}

pub fn touch_account_under(root: &Path, account_id: &str) {
    if let Ok(mut file) = read_accounts_under(root) {
        if let Some(account) = file.accounts.iter_mut().find(|item| item.id == account_id) {
            account.last_used = now_ms();
            let _ = write_accounts_under(root, &file);
        }
    }
}

/// 全局工作目录（启动 cbc 时用）。
pub fn working_dir() -> Option<String> {
    working_dir_under(&data_root())
}

pub fn working_dir_under(root: &Path) -> Option<String> {
    let bytes = std::fs::read(config_path_under(root)).ok()?;
    let config: ConfigFile = serde_json::from_slice(&bytes).ok()?;
    config
        .working_dir
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

/// 设置全局工作目录（传空表示恢复默认：用户主目录）。
pub fn set_working_dir(dir: Option<String>) -> Result<Option<String>, String> {
    set_working_dir_under(&data_root(), dir)
}

pub fn set_working_dir_under(root: &Path, dir: Option<String>) -> Result<Option<String>, String> {
    let value = dir
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let config = ConfigFile {
        working_dir: value.clone(),
    };
    let content = serde_json::to_string_pretty(&config)
        .map_err(|error| format!("序列化 CLI 配置失败: {error}"))?;
    super::super::store::write_atomic(&config_path_under(root), &content)?;
    Ok(value)
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// id 里的非法字符替换掉（id 会当目录名用）。
fn sanitize(value: &str) -> String {
    value
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' || ch == '.' {
                ch
            } else {
                '_'
            }
        })
        .collect()
}

/// 账号 id：uid 优先，其次邮箱，最后用 token 摘要兜底。
pub fn derive_account_id(uid: Option<&str>, email: &str, access_token: &str) -> String {
    if let Some(uid) = uid.map(str::trim).filter(|value| !value.is_empty()) {
        return format!("cli-{}", sanitize(uid));
    }
    let email = email.trim();
    if !email.is_empty() {
        return format!("cli-{}", sanitize(email));
    }
    let digest = sha2::Sha256::digest(access_token.as_bytes());
    format!("cli-tok-{}", hex_prefix(&digest, 8))
}

fn hex_prefix(bytes: &[u8], count: usize) -> String {
    bytes
        .iter()
        .take(count)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// 从本机 cbc 登录态导入一条 CLI 账号。
pub fn account_from_local(parsed: &ParsedCliAuth) -> CliAccount {
    let now = now_ms();
    CliAccount {
        id: derive_account_id(parsed.uid.as_deref(), &parsed.email, &parsed.access_token),
        email: parsed.email.clone(),
        uid: parsed.uid.clone(),
        nickname: parsed.nickname.clone(),
        access_token: parsed.access_token.clone(),
        refresh_token: parsed.refresh_token.clone(),
        token_type: parsed.token_type.clone(),
        expires_at: parsed.expires_at,
        domain: parsed.domain.clone(),
        session_state: parsed.session_state.clone(),
        remark: None,
        source: SOURCE_LOCAL.to_string(),
        profile_raw: parsed.profile.clone(),
        auth_raw: parsed.auth.clone(),
        created_at: now,
        last_used: now,
    }
}

/// 从 CodeBuddy CN（桌面 IDE）账号复制一条 CLI 账号。
///
/// 复制的是**凭据快照**：之后 IDE 那边刷新 token 不会同步到 CLI 侧，
/// 需要时重新复制一次即可。
pub fn account_from_ide(ide: &BuddyAccount) -> CliAccount {
    let now = now_ms();
    let email = if ide.email.trim().is_empty() {
        ide.nickname.clone().unwrap_or_default()
    } else {
        ide.email.clone()
    };
    CliAccount {
        id: derive_account_id(ide.uid.as_deref(), &email, &ide.access_token),
        email,
        uid: ide.uid.clone(),
        nickname: ide.nickname.clone(),
        access_token: ide.access_token.clone(),
        refresh_token: ide.refresh_token.clone(),
        token_type: ide.token_type.clone(),
        expires_at: ide.expires_at,
        domain: ide.domain.clone(),
        session_state: None,
        remark: None,
        source: SOURCE_IDE.to_string(),
        profile_raw: ide.profile_raw.clone(),
        auth_raw: ide.auth_raw.clone(),
        created_at: now,
        last_used: now,
    }
}

/// 从主账号库继承备注到 CLI 账号：仅当来源备注非空时写入，已有 CLI 备注由 upsert 保留。
pub fn inherit_ide_remark(account: &mut CliAccount, remark: Option<&str>) {
    if let Some(remark) = remark.map(str::trim).filter(|value| !value.is_empty()) {
        account.remark = Some(remark.to_string());
    }
}

/// 手动粘贴 token 新增一条 CLI 账号。
pub fn account_from_tokens(
    access_token: String,
    refresh_token: Option<String>,
    token_type: Option<String>,
    label: Option<String>,
) -> CliAccount {
    let now = now_ms();
    let label = label
        .map(|value| value.trim().to_string())
        .unwrap_or_default();
    CliAccount {
        id: derive_account_id(None, &label, &access_token),
        email: label,
        uid: None,
        nickname: None,
        access_token,
        refresh_token,
        token_type,
        expires_at: None,
        domain: None,
        session_state: None,
        remark: None,
        source: SOURCE_TOKEN.to_string(),
        profile_raw: None,
        auth_raw: None,
        created_at: now,
        last_used: now,
    }
}
