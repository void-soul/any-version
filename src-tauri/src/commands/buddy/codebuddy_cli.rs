//! CodeBuddy CLI（cbc）登录态读写。
//!
//! 契约来自 cockpit-tools `crates/cockpit-core/src/modules/codebuddy_cli_auth.rs`
//! （提交 `92816404`「注入 CodeBuddy CLI」）。
//!
//! cbc 把登录态存在 `<CodeBuddyExtension>/Data/Public/auth/Tencent-Cloud.coding-copilot.info`，
//! 是明文 JSON `{account, auth, accounts}`，启动时由官方的 `FileAuthenticationStorage` 直接恢复。
//! 该路径由官方 `getBasePath()` 硬编码，**不吃** `CODEBUDDY_CONFIG_DIR` / `CODEBUDDY_DATA_ROOT` /
//! `CODEBUDDY_HOME`，所以写这个文件等于改本机所有 cbc 进程的登录态。
//!
//! 与 VS Code / JetBrains 插件的存储完全独立：插件不读本文件，cbc 也不读插件的 secret storage，
//! 两者只是账号体系相同。
//!
//! 与 CodeBuddy CN 桌面 IDE 的 `state.vscdb` secret 也独立 —— 桌面端切号不会动这个文件，
//! 反过来这里注入也不会影响桌面端。

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use super::models::BuddyAccount;

pub(crate) mod accounts;
pub(crate) mod parse;
pub(crate) mod sessions;

/// cbc 登录态文件名：官方 `product.json` 的 `authentication.id` 加 `.info`。
pub const CLI_AUTH_FILE_NAME: &str = "Tencent-Cloud.coding-copilot.info";

/// 账号库里 `domain` 为空时的兜底域名（导入账号常见，CodeBuddy CN）。
const DEFAULT_DOMAIN: &str = "www.codebuddy.cn";

/// 写入闸：cbc 刷新 token 时会回写这个文件，两个注入并发会互相覆盖。
static AUTH_WRITE_GATE: Mutex<()> = Mutex::new(());

/// 定位 cbc 登录态所在目录（`<CodeBuddyExtension>/Data/Public/auth`）。
pub fn cli_auth_dir() -> Result<PathBuf, String> {
    Ok(extension_data_root()?
        .join("Data")
        .join("Public")
        .join("auth"))
}

/// 定位 cbc 登录态文件。
pub fn cli_auth_file_path() -> Result<PathBuf, String> {
    Ok(cli_auth_dir()?.join(CLI_AUTH_FILE_NAME))
}

fn extension_data_root() -> Result<PathBuf, String> {
    #[cfg(target_os = "macos")]
    let root = dirs::home_dir()
        .ok_or("无法定位用户主目录")?
        .join("Library")
        .join("Application Support");
    #[cfg(target_os = "windows")]
    let root = dirs::data_local_dir().ok_or("无法定位本地数据目录")?;
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let root = dirs::home_dir()
        .ok_or("无法定位用户主目录")?
        .join(".local")
        .join("share");
    Ok(root.join("CodeBuddyExtension"))
}

/// 登出标记：存在时 cbc 不恢复 session（官方 `getLogoutMarkerPath` 的规则）。
fn logout_marker_path(auth_file: &Path) -> PathBuf {
    PathBuf::from(format!("{}.logged-out", auth_file.to_string_lossy()))
}

fn jwt_claims(token: &str) -> Option<Value> {
    let payload = token.split('.').nth(1)?;
    let decoded = URL_SAFE_NO_PAD.decode(payload).ok()?;
    serde_json::from_slice(&decoded).ok()
}

/// 剩余秒数（`expiresIn` / `refreshExpiresIn` 语义是剩余量，不是绝对时间戳）。
fn remaining_secs(target_ms: i64, now_ms: i64) -> i64 {
    if target_ms > 0 {
        ((target_ms - now_ms) / 1000).max(0)
    } else {
        0
    }
}

/// refresh token 的失效时刻：读它自己的 `exp`，读不到就退回 access token 的有效期。
///
/// 不能写 0：cbc 会据此判断 refresh token 是否还能用，access token 过期后就再也刷不回来。
/// 也不能沿用既有文件里的值 —— 那是上一个账号的，会让 cbc 误以为这个 refresh token 还能用。
fn refresh_expires_at(account: &BuddyAccount, expires_at: i64) -> i64 {
    if let Some(exp) = account
        .refresh_token
        .as_deref()
        .and_then(jwt_claims)
        .and_then(|claims| claims.get("exp").and_then(Value::as_i64))
    {
        return exp * 1000;
    }
    expires_at
}

/// SSO 会话状态：账号导入时可能带着，没有就从 access token 的 claim 里取。
///
/// `auth_raw` 可能是完整 session（带 auth 包装），也可能就是 auth 对象本身，两种都要认。
fn session_state(account: &BuddyAccount, access_token: &str) -> String {
    if let Some(raw) = account.auth_raw.as_ref() {
        let candidates = [
            raw.get("auth").and_then(|auth| auth.get("sessionState")),
            raw.get("sessionState"),
        ];
        for value in candidates.into_iter().flatten() {
            if let Some(text) = value.as_str().filter(|value| !value.is_empty()) {
                return text.to_string();
            }
        }
    }
    jwt_claims(access_token)
        .and_then(|claims| {
            claims
                .get("session_state")
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .unwrap_or_default()
}

fn setdefault(map: &mut Map<String, Value>, key: &str, value: Value) {
    if !map.contains_key(key) {
        map.insert(key.to_string(), value);
    }
}

/// 构造 `account` 对象：以 `profile_raw` 为底，只覆盖账号身份字段。
///
/// 字段集对齐 cockpit-tools `codebuddy_ext_session.rs::build_account_obj` —— 官方客户端
/// 靠这些键恢复身份（`uin` / `sso` / `idp` / `oneidAccountId` / `deployStatus` 等），
/// 缺字段会被判成未登录。
fn build_account_obj(account: &BuddyAccount) -> Value {
    let mut obj: Map<String, Value> = Map::new();
    if let Some(Value::Object(m)) = &account.profile_raw {
        obj.extend(m.clone());
    }
    obj.insert(
        "uid".to_string(),
        json!(account.uid.clone().unwrap_or_default()),
    );
    obj.insert(
        "nickname".to_string(),
        json!(account.nickname.clone().unwrap_or_default()),
    );
    // email 用 nickname 兜底：导入账号的 email 常为空（profile_raw 里甚至是 null），
    // 会让客户端界面显示空白。
    let email = if account.email.trim().is_empty() {
        account
            .nickname
            .clone()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_default()
    } else {
        account.email.clone()
    };
    obj.insert("email".to_string(), json!(email));
    setdefault(&mut obj, "type", json!("personal"));
    setdefault(&mut obj, "accountType", json!(""));
    setdefault(&mut obj, "idp", json!(""));
    setdefault(&mut obj, "oneidAccountId", json!(""));
    setdefault(&mut obj, "areaInfoComplete", json!(false));
    setdefault(&mut obj, "isCurrentOneIdEnterprise", json!(false));
    setdefault(&mut obj, "isCurrentOneIdPersonal", json!(false));
    setdefault(&mut obj, "isFirstLogin", json!(false));
    setdefault(&mut obj, "isCreator", json!(false));
    setdefault(&mut obj, "isAdmin", json!(false));
    setdefault(&mut obj, "uin", json!(""));
    setdefault(&mut obj, "phoneNumber", json!(""));
    setdefault(&mut obj, "lastLogin", json!(true));
    setdefault(&mut obj, "pluginEnabled", json!(true));
    setdefault(
        &mut obj,
        "deployStatus",
        json!({"statusCode": 0, "statusMsg": "", "detailMsg": ""}),
    );
    setdefault(
        &mut obj,
        "sso",
        json!({"domain": "", "domainModifiedTimes": 0}),
    );
    Value::Object(obj)
}

/// 构造 cbc 登录态 JSON（merge 语义）。
///
/// 顶层只有 `account` / `auth` / `accounts` 三键 —— 扩展插件载荷里的 `id` / `token` /
/// `converted` 不属于这个文件。以既有内容为底保留 cbc 的私有键，只覆盖账号身份与令牌。
pub fn build_cli_auth_json(account: &BuddyAccount, existing: Option<&str>) -> String {
    let domain = account
        .domain
        .clone()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_DOMAIN.to_string());
    let access_token = account.access_token.clone();
    let refresh_token = account.refresh_token.clone().unwrap_or_default();
    let token_type = account
        .token_type
        .clone()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| "Bearer".to_string());
    let expires_at = account.expires_at.unwrap_or(0);
    let now = chrono::Utc::now().timestamp_millis();

    // 既有内容解析失败意味着 cbc 的私有字段会丢，必须留痕而不是静默重建。
    let mut root: Map<String, Value> = match existing {
        Some(raw) => match serde_json::from_str::<Value>(raw) {
            Ok(Value::Object(map)) => map,
            Ok(_) => {
                eprintln!("[CodeBuddy CLI Auth] 既有登录态不是 JSON 对象，按新载荷重建（cbc 私有字段将丢失）");
                Map::new()
            }
            Err(error) => {
                eprintln!(
                    "[CodeBuddy CLI Auth] 既有登录态解析失败，按新载荷重建（cbc 私有字段将丢失）: {error}"
                );
                Map::new()
            }
        },
        None => Map::new(),
    };

    let mut auth: Map<String, Value> = root
        .get("auth")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();

    let mut account_obj = build_account_obj(account);
    if let Some(map) = account_obj.as_object_mut() {
        map.insert("lastLogin".to_string(), json!(true));
        setdefault(map, "uniqueUserId", json!(""));
        setdefault(map, "logOutEnable", json!(false));
    }

    auth.insert("accessToken".to_string(), json!(access_token));
    auth.insert("refreshToken".to_string(), json!(refresh_token));
    auth.insert("tokenType".to_string(), json!(token_type));
    auth.insert("domain".to_string(), json!(domain));
    auth.insert("expiresAt".to_string(), json!(expires_at));
    auth.insert(
        "expiresIn".to_string(),
        json!(remaining_secs(expires_at, now)),
    );
    let refresh_expires_at = refresh_expires_at(account, expires_at);
    auth.insert("refreshExpiresAt".to_string(), json!(refresh_expires_at));
    auth.insert(
        "refreshExpiresIn".to_string(),
        json!(remaining_secs(refresh_expires_at, now)),
    );
    auth.insert("lastRefreshTime".to_string(), json!(now));
    auth.insert(
        "sessionState".to_string(),
        json!(session_state(account, &access_token)),
    );

    root.insert("account".to_string(), account_obj.clone());
    root.insert("auth".to_string(), Value::Object(auth));
    // accounts[] 用替换语义只留注入的这个账号：cbc 只有一份 auth.accessToken，
    // 留着历史账号只会造出点不动的幽灵条目。
    root.insert("accounts".to_string(), json!([account_obj]));

    Value::Object(root).to_string()
}

/// 把账号写进本机默认的 cbc 登录态文件。返回写入路径。
pub fn write_account_to_cli_auth_file(account: &BuddyAccount) -> Result<PathBuf, String> {
    let auth_file = cli_auth_file_path()?;
    write_account_to_auth_file_at(account, &auth_file)?;
    Ok(auth_file)
}

/// 写入指定路径的 cbc 登录态文件。
pub(crate) fn write_account_to_auth_file_at(
    account: &BuddyAccount,
    auth_file: &Path,
) -> Result<(), String> {
    // 没有令牌就没有可注入的东西；放行只会让后续的回读校验恒真通过。
    if account.access_token.trim().is_empty() {
        return Err("账号缺少访问令牌，无法注入 CodeBuddy CLI".to_string());
    }
    let _guard = AUTH_WRITE_GATE
        .lock()
        .map_err(|_| "CodeBuddy CLI 登录态写入锁已损坏".to_string())?;

    let marker_path = logout_marker_path(auth_file);
    let marker_hash = match fs::read(&marker_path) {
        Ok(bytes) => Some(Sha256::digest(bytes).into()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(format!("读取 CodeBuddy CLI 登出标记失败: {error}")),
    };

    let existing = match fs::read(auth_file) {
        Ok(bytes) => Some(bytes),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(format!("读取现有 CodeBuddy CLI 登录信息失败: {error}")),
    };
    let existing_text = existing
        .as_deref()
        .map(std::str::from_utf8)
        .transpose()
        .map_err(|error| format!("现有 CodeBuddy CLI 登录信息不是 UTF-8 文本: {error}"))?;
    if let Some(text) = existing_text {
        // 必须是 JSON 对象：数组/标量虽然合法，但重建会丢掉 cbc 的全部私有字段，
        // 与「解析失败即中止」是同一条底线。
        match serde_json::from_str::<Value>(text) {
            Ok(Value::Object(_)) => {}
            Ok(_) => {
                return Err("现有 CodeBuddy CLI 登录信息不是 JSON 对象，已停止覆盖".to_string())
            }
            Err(_) => {
                return Err("现有 CodeBuddy CLI 登录信息不是有效 JSON，已停止覆盖".to_string())
            }
        }
    }

    let content = build_cli_auth_json(account, existing_text);
    let injected_hash: [u8; 32] = Sha256::digest(content.as_bytes()).into();
    if let Some(existing_bytes) = existing.as_deref() {
        // cbc 刷新 token 时会回写这个文件：写入前再核对一次旧字节，避免覆盖掉它刚写下的新内容。
        let expected: [u8; 32] = Sha256::digest(existing_bytes).into();
        let written = super::store::write_atomic_if_hash_matches(
            &auth_file.to_path_buf(),
            &expected,
            &content,
        )?;
        if !written {
            return Err(
                "CodeBuddy CLI 登录信息在注入期间被 cbc 更新，已停止覆盖，请重试".to_string(),
            );
        }
    } else {
        // 文件原本不存在时同样不能盲写：cbc 可能刚好在这期间完成登录并写出了文件，
        // 覆盖它等于丢掉用户刚做的登录。
        if auth_file.exists() {
            return Err(
                "CodeBuddy CLI 登录信息在注入期间被 cbc 写入，已停止覆盖，请重试".to_string(),
            );
        }
        super::store::write_atomic(&auth_file.to_path_buf(), &content)?;
    }

    finish_logout_marker(
        auth_file,
        &marker_path,
        marker_hash,
        injected_hash,
        existing_text,
    )?;

    let written = fs::read_to_string(auth_file)
        .map_err(|error| format!("校验 CodeBuddy CLI 登录信息失败: {error}"))?;
    let written_json: Value = serde_json::from_str(&written)
        .map_err(|error| format!("校验 CodeBuddy CLI 登录信息失败: {error}"))?;
    let written_token = written_json
        .get("auth")
        .and_then(|auth| auth.get("accessToken"))
        .and_then(Value::as_str);
    if written_token != Some(account.access_token.as_str()) {
        return Err(format!(
            "校验 CodeBuddy CLI 登录信息失败，未写入目标账号: {}",
            auth_file.display()
        ));
    }
    for key in ["account", "auth", "accounts"] {
        if written_json.get(key).is_none() {
            return Err(format!(
                "校验 CodeBuddy CLI 登录信息失败，缺少官方字段 {key}"
            ));
        }
    }

    Ok(())
}

/// 清理登出标记；失败则回滚刚写入的登录文件。
///
/// 标记删不掉时 cbc 启动时就不会恢复 session —— 必须报错并把登录文件恢复原状，
/// 否则界面提示「已生效」而实际仍是登出态。
fn finish_logout_marker(
    auth_file: &Path,
    marker_path: &Path,
    marker_hash: Option<[u8; 32]>,
    injected_hash: [u8; 32],
    previous_auth: Option<&str>,
) -> Result<(), String> {
    let cleanup = (|| {
        if let Some(hash) = marker_hash {
            if marker_path.exists() {
                fs::remove_file(marker_path)
                    .map_err(|error| format!("清理 CodeBuddy CLI 登出标记失败: {error}"))?;
            }
            let _ = hash;
        }
        match fs::symlink_metadata(marker_path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(format!("检查 CodeBuddy CLI 登出标记失败: {error}")),
            Ok(_) => Err("CodeBuddy CLI 登出标记在注入期间被更新".to_string()),
        }
    })();
    let Err(error) = cleanup else {
        return Ok(());
    };
    let restored = match previous_auth {
        Some(previous) => super::store::write_atomic_if_hash_matches(
            &auth_file.to_path_buf(),
            &injected_hash,
            previous,
        ),
        None => {
            if auth_file.exists() {
                fs::remove_file(auth_file)
                    .map_err(|error| format!("回滚 CodeBuddy CLI 登录文件失败: {error}"))?;
            }
            Ok(true)
        }
    };
    match restored {
        Ok(true) => Err(format!("{error}；已恢复注入前的登录文件状态")),
        Ok(false) => Err(format!("{error}；登录文件已被其他程序更新，保留当前内容")),
        Err(restore_error) => Err(format!(
            "{error}；登录文件可能已写入，恢复失败: {restore_error}"
        )),
    }
}

#[cfg(test)]
#[path = "codebuddy_cli/tests.rs"]
mod tests;
