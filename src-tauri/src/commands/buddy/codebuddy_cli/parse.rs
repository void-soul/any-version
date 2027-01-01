//! 解析本机 CodeBuddy CLI 的登录态文件。
//!
//! 写入侧的契约在 `super`（`codebuddy_cli.rs`）；这里是它的镜像 —— 把同一份 JSON
//! 读回账号信息，供「从本机 cbc 登录态导入账号」使用。
//!
//! 落盘结构（官方 `FileAuthenticationStorage`）：
//! ```json
//! { "account": { "uid": "...", "email": "..." }, "auth": { "accessToken": "..." } }
//! ```

use serde_json::Value;

/// 从 cbc 登录态里读出的账号信息。
#[derive(Debug, Clone)]
pub struct ParsedCliAuth {
    pub uid: Option<String>,
    pub email: String,
    pub nickname: Option<String>,
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub token_type: Option<String>,
    pub domain: Option<String>,
    pub expires_at: Option<i64>,
    pub session_state: Option<String>,
    /// cbc 的 `account` 对象：原样保留，注入时用它还原身份字段。
    pub profile: Option<Value>,
    /// cbc 的 `auth` 对象：原样保留，注入时用它还原 sessionState 等。
    pub auth: Option<Value>,
}

/// 取文本值；数字也当字符串用（`uin` / `uid` 有时是数字）。
fn text(value: Option<&Value>) -> Option<String> {
    match value {
        Some(Value::String(value)) => {
            let trimmed = value.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        }
        Some(Value::Number(value)) => Some(value.to_string()),
        _ => None,
    }
}

/// 毫秒时间戳归一：cbc 写的是毫秒，个别版本写秒。
fn millis(value: Option<&Value>) -> Option<i64> {
    let raw = value.and_then(Value::as_i64)?;
    if raw <= 0 {
        return None;
    }
    Some(if raw < 1_000_000_000_000 {
        raw * 1000
    } else {
        raw
    })
}

/// 解析 cbc 登录态 JSON。
pub fn parse_cli_auth_json(raw: &str) -> Result<ParsedCliAuth, String> {
    let root: Value = serde_json::from_str(raw)
        .map_err(|error| format!("CodeBuddy CLI 登录信息不是有效 JSON: {error}"))?;
    let account = root
        .get("account")
        .filter(|value| value.is_object())
        .cloned()
        .or_else(|| {
            root.get("accounts")
                .and_then(|value| value.get(0))
                .filter(|value| value.is_object())
                .cloned()
        })
        .unwrap_or(Value::Null);
    let auth = root
        .get("auth")
        .filter(|value| value.is_object())
        .cloned()
        .unwrap_or(Value::Null);

    let access_token = text(auth.get("accessToken"))
        .ok_or("CodeBuddy CLI 登录信息里没有 accessToken，请先在 cbc 里登录一次")?;

    Ok(ParsedCliAuth {
        uid: text(account.get("uid")).or_else(|| text(account.get("uin"))),
        email: text(account.get("email")).unwrap_or_default(),
        nickname: text(account.get("nickname")),
        access_token,
        refresh_token: text(auth.get("refreshToken")),
        token_type: text(auth.get("tokenType")),
        domain: text(auth.get("domain")),
        expires_at: millis(auth.get("expiresAt")),
        session_state: text(auth.get("sessionState")),
        profile: if account.is_object() {
            Some(account)
        } else {
            None
        },
        auth: if auth.is_object() { Some(auth) } else { None },
    })
}

/// 读取本机 cbc 当前的登录态。
pub fn read_local_cli_auth() -> Result<ParsedCliAuth, String> {
    let path = super::cli_auth_file_path()?;
    let raw = std::fs::read_to_string(&path).map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            "本机没有 CodeBuddy CLI 登录信息，请先在 cbc 里登录一次".to_string()
        } else {
            format!("读取 CodeBuddy CLI 登录信息失败: {error}")
        }
    })?;
    parse_cli_auth_json(&raw)
}
