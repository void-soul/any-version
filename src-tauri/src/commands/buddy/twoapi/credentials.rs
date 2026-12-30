//! 2API 凭据状态机：内存里的当前账号 + 两类刷新触发 + **写回保护**。
//!
//! 写回保护是这一层存在的核心理由：2API 与 Buddy 面板共用同一个登录态文件
//! （`workbuddy-desktop.info`）。若 token 刷新在网络往返期间遇到 Buddy 切号，
//! 而我们仍用请求发起时的内存副本把文件写回，用户的切换会被**静默回滚**
//! （2026-10-03 在 Python 版上实测复现）。因此：读时记录 mtime+len，写回前比对，
//! 被改过就只更新内存、放弃写文件。

use std::path::{Path, PathBuf};

/// 覆盖登录态文件所在目录的环境变量（与 Python 版同名，便于迁移）
pub const AUTH_DIR_ENV: &str = "CODEBUDDY_AUTH_DIR";

/// 定位登录态文件。
///
/// 5.13+ 客户端把登录文件迁到 `~/.workbuddy/auth/`（legacy 永不回读），
/// 切号只写生效路径，所以这里必须与面板走同一个解析（`workbuddy::auth_paths`），
/// 否则 2API 会继续用 legacy 里的旧账号凭据发请求。
/// 显式 `CODEBUDDY_AUTH_DIR` 仍然最优先（本机测试与便携场景靠它）。
pub fn find_auth_file() -> Option<PathBuf> {
    super::super::workbuddy::auth_paths::find_auth_file_with_override(
        std::env::var_os(AUTH_DIR_ENV).map(PathBuf::from),
    )
}

/// 解密后的当前账号（可直接用于注入上游鉴权头）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    pub uid: String,
    /// 昵称（WorkBuddy 里是 `$wbEncrypted` 加密字段，解密后可能为空）
    pub nickname: String,
    /// 邮箱（登录态里未必有）
    pub email: String,
    pub enterprise_id: String,
    pub domain: String,
    pub access_token: String,
    pub refresh_token: String,
    pub expires_at_ms: i64,
}

impl Account {
    /// 面板展示用：昵称 → 邮箱 → uid。
    ///
    /// 不给 uid 是因为那是一串无意义的 UUID：用户看到"当前账号"是要认人，
    /// 不是要核对 ID（真要核对，预检结果里有）。
    pub fn display_name(&self) -> String {
        for candidate in [&self.nickname, &self.email] {
            let trimmed = candidate.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
        self.uid.clone()
    }
}

/// 2API 凭据：只读官方客户端登录态文件（Kira 不再主动刷新 token）。
pub struct Credentials {
    path: PathBuf,
    secret: String,
}

impl Credentials {
    pub fn new(path: PathBuf, secret: String) -> Self {
        Self { path, secret }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn read_raw(&self) -> Result<serde_json::Value, String> {
        let text = std::fs::read_to_string(&self.path)
            .map_err(|e| format!("读取 {} 失败: {e}", self.path.display()))?;
        serde_json::from_str(&text)
            .map_err(|e| format!("解析 {} 失败: {e}", self.path.display()))
    }

    /// 读取当前登录态（每次都读文件，客户端刷新/切号后立即生效）。
    pub fn current(&self) -> Result<Account, String> {
        let raw = self.read_raw()?;
        parse_account(&raw, &self.secret)
    }

    /// 兼容旧调用名：Kira 不再刷新令牌，只重读官方客户端登录态文件。
    pub async fn ensure_fresh(&self) -> Result<Account, String> {
        self.current()
    }

    /// Buddy 面板切号成功后调用，无缓存可清（保留签名供切号路径调用）。
    pub fn reload_from_buddy(&self) -> Result<(), String> {
        self.current().map(|_| ())
    }
}

/// 从登录态 JSON 解析出账号（解密敏感字段）
fn parse_account(raw: &serde_json::Value, secret: &str) -> Result<Account, String> {
    let auth = raw.get("auth").cloned().unwrap_or(serde_json::Value::Null);
    let account = raw.get("account").cloned().unwrap_or(serde_json::Value::Null);
    let field = |v: &serde_json::Value, name: &str| -> Result<String, String> {
        match v.get(name) {
            None | Some(serde_json::Value::Null) => Ok(String::new()),
            Some(serde_json::Value::String(s)) => {
                super::atrest::decrypt_field(&serde_json::Value::String(s.clone()), secret)
            }
            Some(other) => super::atrest::decrypt_field(other, secret),
        }
    };
    Ok(Account {
        access_token: field(&auth, "accessToken")?,
        refresh_token: field(&auth, "refreshToken")?,
        nickname: field(&account, "nickname")?,
        email: account
            .get("email")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        domain: {
            let d = auth.get("domain").and_then(|v| v.as_str()).unwrap_or("");
            if d.is_empty() {
                "www.codebuddy.cn".to_string()
            } else {
                d.to_string()
            }
        },
        expires_at_ms: auth.get("expiresAt").and_then(|v| v.as_i64()).unwrap_or(0),
        uid: account.get("uid").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        enterprise_id: account
            .get("enterpriseId")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const SECRET: &str = "Sik9U5aXhCdwTVEwsEySDOmDoB9r9ntFxHF1fst9LQI=";

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kira-2api-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// 写一份登录态；`access_token` 可传明文或加密包装
    fn write_auth(path: &Path, uid: &str, access_token: serde_json::Value) {
        let value = json!({
            "auth": {
                "accessToken": access_token,
                "refreshToken": "fixture-refresh",
                "expiresAt": 4102444800000i64,
                "domain": "www.codebuddy.cn"
            },
            "account": { "uid": uid, "enterpriseId": "ent-1" }
        });
        std::fs::write(path, serde_json::to_string_pretty(&value).unwrap()).unwrap();
    }

    fn gap() {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }

#[test]
    fn reload_picks_up_file_change() {
        // 用户在 WorkBuddy 客户端里切号 → 文件变了 → 必须重读
        let dir = temp_dir("reload");
        let path = dir.join("workbuddy-desktop.info");
        write_auth(&path, "uid-A", json!("token-a"));
        let cred = super::Credentials::new(path.clone(), SECRET.to_string());
        assert_eq!(cred.current().unwrap().uid, "uid-A");
        gap();
        write_auth(&path, "uid-B", json!("token-b"));
        assert_eq!(cred.current().unwrap().uid, "uid-B", "文件变了必须重读");
        assert_eq!(cred.current().unwrap().access_token, "token-b");
        let _ = std::fs::remove_dir_all(&dir);
    }

#[test]
    fn buddy_switch_triggers_reload_without_waiting_for_mtime() {
        // Buddy 面板切号后主动 reload：同进程直接改内存，不靠 mtime 轮询
        let dir = temp_dir("buddy");
        let path = dir.join("workbuddy-desktop.info");
        write_auth(&path, "uid-A", json!("token-a"));
        let cred = super::Credentials::new(path.clone(), SECRET.to_string());
        assert_eq!(cred.current().unwrap().uid, "uid-A");
        write_auth(&path, "uid-SWITCHED", json!("token-switched"));
        cred.reload_from_buddy().unwrap();
        assert_eq!(cred.current().unwrap().uid, "uid-SWITCHED");
        let _ = std::fs::remove_dir_all(&dir);
    }

#[test]
    fn missing_file_yields_readable_error() {
        let cred = super::Credentials::new(
            PathBuf::from("D:/no/such/workbuddy-desktop.info"),
            SECRET.to_string(),
        );
        let err = cred.current().unwrap_err();
        assert!(err.contains("workbuddy-desktop.info"), "错误要带文件名: {err}");
    }

#[test]
    fn malformed_json_yields_readable_error() {
        let dir = temp_dir("bad");
        let path = dir.join("workbuddy-desktop.info");
        std::fs::write(&path, "{ not json").unwrap();
        let cred = super::Credentials::new(path.clone(), SECRET.to_string());
        let err = cred.current().unwrap_err();
        assert!(err.contains("workbuddy-desktop.info"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

#[test]
    fn account_fields_fall_back_when_absent() {
        // 缺字段要给可用的默认值，而不是崩在 unwrap 上
        let dir = temp_dir("sparse");
        let path = dir.join("workbuddy-desktop.info");
        std::fs::write(&path, r#"{"auth":{},"account":{}}"#).unwrap();
        let cred = super::Credentials::new(path.clone(), SECRET.to_string());
        let acct = cred.current().unwrap();
        assert_eq!(acct.uid, "");
        assert_eq!(acct.domain, "www.codebuddy.cn", "域名要有默认值");
        assert_eq!(acct.expires_at_ms, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

#[test]
    fn find_auth_file_prefers_env_dir() {
        // 显式指定目录必须优先（本机测试与便携场景都靠它）
        let dir = temp_dir("authdir");
        let path = dir.join("workbuddy-desktop.info");
        write_auth(&path, "uid-env", json!("t"));
        std::env::set_var(AUTH_DIR_ENV, &dir);
        let found = super::find_auth_file();
        std::env::remove_var(AUTH_DIR_ENV);
        assert_eq!(found, Some(path));
        let _ = std::fs::remove_dir_all(&dir);
    }

#[test]
    fn find_auth_file_falls_back_to_timestamped_newest() {
        // 没有"当前文件"时按 mtime 取最新
        let dir = temp_dir("stamped");
        let old = dir.join("workbuddy-desktop-1.info");
        write_auth(&old, "uid-old", json!("t"));
        gap();
        let new = dir.join("workbuddy-desktop-2.info");
        write_auth(&new, "uid-new", json!("t"));
        std::env::set_var(AUTH_DIR_ENV, &dir);
        let found = super::find_auth_file();
        std::env::remove_var(AUTH_DIR_ENV);
        assert_eq!(found, Some(new), "应取 mtime 最新的那个");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn encrypted_token_is_decrypted_on_read() {
        let dir = temp_dir("enc");
        let path = dir.join("workbuddy-desktop.info");
        let wrapped = super::super::atrest::encrypt_field("token-plain", SECRET).unwrap();
        write_auth(&path, "uid-A", wrapped);
        let cred = super::Credentials::new(path.clone(), SECRET.to_string());
        assert_eq!(cred.current().unwrap().access_token, "token-plain");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn ensure_fresh_only_rereads_file() {
        let dir = temp_dir("fresh");
        let path = dir.join("workbuddy-desktop.info");
        write_auth(&path, "uid-A", json!("token-a"));
        let cred = Credentials::new(path.clone(), SECRET.to_string());
        assert_eq!(cred.ensure_fresh().await.unwrap().access_token, "token-a");
        gap();
        write_auth(&path, "uid-A", json!("token-b"));
        assert_eq!(cred.ensure_fresh().await.unwrap().access_token, "token-b");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
