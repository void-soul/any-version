//! 客户端登录态的只读令牌同步。
//!
//! 背景（2026-12-29 真机故障）：Kira 与官方客户端（WorkBuddy 桌面端 / CodeBuddy CN）
//! 共用同一份 SSO 会话。任一方刷新令牌后旧 refreshToken 即失效，另一方再用旧串
//! 刷新会被服务端判成 reuse 并吊销整个会话（客户端被踢下线、Kira 侧 401）。
//!
//! 现在 Kira **不再主动调用 `/auth/token/refresh`**，改为在发起业务请求前只读
//! 读取官方客户端当前的登录文件：同一账号且客户端那份令牌更新时，同步进 Kira
//! 账号库。刷新完全交给官方客户端，Kira 只读不写 refresh。

use std::time::Duration;

use base64::Engine;
use serde_json::Value;
use tauri::Emitter;

use super::api::STATUS_AUTH_REVOKED;
use super::models::{BuddyAccount, BuddyPlatform};
use super::store;

/// 客户端令牌巡查事件：账号列表需要重新加载令牌/有效期/当前账号。
pub const ACCOUNT_TOKENS_CHANGED_EVENT: &str = "buddy-account-tokens-changed";
/// 巡查间隔：与 2API 旧巡查一致的 30 秒。
const CLIENT_WATCH_INTERVAL: Duration = Duration::from_secs(30);

/// 读取官方客户端当前登录账号（只读，不发任何网络请求）。
pub(crate) fn client_account_snapshot(platform: BuddyPlatform) -> Option<BuddyAccount> {
    match platform {
        BuddyPlatform::Workbuddy => {
            if super::workbuddy::logout_marker_present() {
                return None;
            }
            super::workbuddy::import_payload_from_local(platform)
                .ok()
                .flatten()
        }
        BuddyPlatform::CodebuddyCn => super::codebuddy_cn::import_payload_from_local()
            .ok()
            .flatten(),
    }
}

fn jwt_claim_seconds(token: &str, name: &str) -> Option<i64> {
    let payload = token.split('.').nth(1)?;
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload.trim_end_matches('='))
        .or_else(|_| base64::engine::general_purpose::STANDARD.decode(payload))
        .ok()?;
    let value: Value = serde_json::from_slice(&bytes).ok()?;
    value
        .get(name)
        .and_then(|v| v.as_i64())
        .filter(|seconds| *seconds > 0)
}

fn auth_raw_last_refresh_ms(account: &BuddyAccount) -> Option<i64> {
    let raw = account.auth_raw.as_ref()?;
    let value = raw
        .get("lastRefreshTime")
        .or_else(|| raw.get("auth").and_then(|a| a.get("lastRefreshTime")))?;
    let ms = value
        .as_i64()
        .or_else(|| value.as_str()?.trim().parse::<i64>().ok())?;
    if ms <= 0 {
        return None;
    }
    Some(if ms < 100_000_000_000 {
        ms.saturating_mul(1000)
    } else {
        ms
    })
}

/// 令牌新鲜度：优先比到期时间，其次比签发时间。
fn token_freshness(account: &BuddyAccount) -> (i64, i64) {
    let expiry = account
        .expires_at
        .filter(|v| *v > 0)
        .or_else(|| jwt_claim_seconds(&account.access_token, "exp").map(|s| s.saturating_mul(1000)))
        .unwrap_or(0);
    let issued = jwt_claim_seconds(&account.access_token, "iat")
        .map(|s| s.saturating_mul(1000))
        .or_else(|| auth_raw_last_refresh_ms(account))
        .unwrap_or(0);
    (expiry, issued)
}

fn same_identity(account: &BuddyAccount, local: &BuddyAccount) -> bool {
    let uid = account
        .uid
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let local_uid = local
        .uid
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if let (Some(a), Some(b)) = (uid, local_uid) {
        return a == b;
    }
    let email = account.email.trim();
    let local_email = local.email.trim();
    !email.is_empty() && email.eq_ignore_ascii_case(local_email)
}

/// 纯判定：客户端登录态是否属于同一账号且令牌更新，需要同步。
pub(crate) fn client_token_is_newer(account: &BuddyAccount, local: &BuddyAccount) -> bool {
    if !same_identity(account, local) {
        return false;
    }
    let incoming = local.access_token.trim();
    if incoming.is_empty() || incoming == account.access_token.as_str() {
        return false;
    }
    token_freshness(local) > token_freshness(account)
}

/// 合并客户端更新后的令牌；不需要同步时返回 None。
pub(crate) fn merge_client_token(
    account: &BuddyAccount,
    local: &BuddyAccount,
) -> Option<BuddyAccount> {
    if !client_token_is_newer(account, local) {
        return None;
    }
    let mut merged = account.clone();
    merged.access_token = local.access_token.clone();
    if local.refresh_token.is_some() {
        merged.refresh_token = local.refresh_token.clone();
    }
    if local.expires_at.is_some() {
        merged.expires_at = local.expires_at;
    }
    if local.domain.is_some() {
        merged.domain = local.domain.clone();
    }
    if local.token_type.is_some() {
        merged.token_type = local.token_type.clone();
    }
    merged.auth_raw = local.auth_raw.clone();
    // 客户端持有着有效的新令牌 → 之前的吊销结论作废，清掉旧错误。
    if merged.status.as_deref() == Some(STATUS_AUTH_REVOKED) {
        merged.status = Some("normal".to_string());
        merged.status_reason = None;
        merged.quota_query_last_error = None;
        merged.quota_query_last_error_at = None;
    }
    Some(merged)
}

/// 从官方客户端登录文件读取最新令牌并合并（不落盘）。
pub fn sync_account_tokens(
    platform: BuddyPlatform,
    account: &BuddyAccount,
) -> Option<BuddyAccount> {
    let local = client_account_snapshot(platform)?;
    merge_client_token(account, &local)
}

/// 用已读取的客户端快照合并（批量场景只读一次客户端文件）。
pub(crate) fn merge_with_snapshot(
    account: &BuddyAccount,
    snapshot: Option<&BuddyAccount>,
) -> Option<BuddyAccount> {
    merge_client_token(account, snapshot?)
}

/// 同步并写回 Kira 账号库，返回最新账号（没变化/读取失败时返回原账号）。
pub fn sync_account_tokens_and_persist(
    platform: BuddyPlatform,
    account: &BuddyAccount,
) -> BuddyAccount {
    let Some(updated) = sync_account_tokens(platform, account) else {
        return account.clone();
    };
    match store::upsert_account(platform, updated.clone()) {
        Ok(saved) => saved,
        Err(error) => {
            eprintln!(
                "[Buddy Sync] 账号 {} 客户端令牌写回失败（继续用内存中的新令牌）: {}",
                account.id, error
            );
            updated
        }
    }
}

/// 巡查命中的目标账号：客户端当前登录身份对应的 Kira 账号。
struct ResolvedTarget {
    account: BuddyAccount,
    current_changed: bool,
}

/// 选出生效账号：优先当前账号标记且身份匹配，否则按身份匹配（客户端切号后跟随）。
fn resolve_current_target(
    accounts: &[BuddyAccount],
    snapshot: &BuddyAccount,
    stored_current: Option<&str>,
) -> Option<ResolvedTarget> {
    if let Some(account) = stored_current.and_then(|id| {
        accounts
            .iter()
            .find(|account| account.id == id && same_identity(account, snapshot))
    }) {
        return Some(ResolvedTarget {
            account: account.clone(),
            current_changed: false,
        });
    }
    let account = accounts
        .iter()
        .find(|account| same_identity(account, snapshot))?;
    Some(ResolvedTarget {
        account: account.clone(),
        current_changed: stored_current != Some(account.id.as_str()),
    })
}

struct SyncOutcome {
    account_id: String,
    changed: bool,
}

/// 把客户端快照同步进 Kira 账号库，必要时更新「当前账号」标记。
fn sync_snapshot_to_store(platform: BuddyPlatform, snapshot: &BuddyAccount) -> Option<SyncOutcome> {
    let accounts = store::list_accounts(platform);
    let stored_current = store::get_current_account_id(platform);
    let target = resolve_current_target(&accounts, snapshot, stored_current.as_deref())?;
    let mut changed = false;
    if target.current_changed {
        match store::set_current_account_id(platform, Some(&target.account.id)) {
            Ok(()) => changed = true,
            Err(error) => eprintln!(
                "[Buddy Sync] 更新 {} 当前账号标记失败: {}",
                platform.as_str(),
                error
            ),
        }
    }
    if let Some(merged) = merge_client_token(&target.account, snapshot) {
        match store::upsert_account(platform, merged) {
            Ok(_) => changed = true,
            Err(error) => eprintln!(
                "[Buddy Sync] 账号 {} 客户端令牌写回失败: {}",
                target.account.id, error
            ),
        }
    }
    Some(SyncOutcome {
        account_id: target.account.id,
        changed,
    })
}

/// 2API 热更新的变更判据：客户端登录的 uid 或 access token 变了。
fn client_identity_key(snapshot: &BuddyAccount) -> (String, String) {
    (
        snapshot.uid.clone().unwrap_or_default(),
        snapshot.access_token.clone(),
    )
}

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct AccountTokensChanged {
    platform: &'static str,
    account_id: String,
}

fn emit_account_tokens_changed(app: &tauri::AppHandle, platform: BuddyPlatform, account_id: &str) {
    let _ = app.emit(
        ACCOUNT_TOKENS_CHANGED_EVENT,
        AccountTokensChanged {
            platform: platform.as_str(),
            account_id: account_id.to_string(),
        },
    );
}

/// 启动两平台客户端令牌巡查：客户端刷新令牌或切号后，Kira 生效账号自动跟随并落盘。
pub fn start_client_token_watcher(app: tauri::AppHandle) {
    crate::runtime_tasks::spawn_task("buddy", "client-token-watch", async move {
        let mut last_workbuddy = client_account_snapshot(BuddyPlatform::Workbuddy)
            .map(|snapshot| client_identity_key(&snapshot));
        let mut twoapi_retry = false;
        loop {
            tokio::time::sleep(CLIENT_WATCH_INTERVAL).await;
            for platform in [BuddyPlatform::Workbuddy, BuddyPlatform::CodebuddyCn] {
                let snapshot = client_account_snapshot(platform);
                if platform == BuddyPlatform::Workbuddy {
                    match snapshot.as_ref() {
                        Some(snapshot) => {
                            let key = client_identity_key(snapshot);
                            if last_workbuddy.as_ref() != Some(&key) || twoapi_retry {
                                match super::twoapi::on_account_switched().await {
                                    Ok(_) => {
                                        super::twoapi::clear_sync_error();
                                        last_workbuddy = Some(key);
                                        twoapi_retry = false;
                                    }
                                    Err(error) => {
                                        eprintln!("[Buddy Sync] 2API 凭据同步失败：{error}");
                                        super::twoapi::note_sync_error(&error);
                                        twoapi_retry = true;
                                    }
                                }
                            }
                        }
                        None => {
                            last_workbuddy = None;
                            twoapi_retry = false;
                        }
                    }
                }
                let Some(snapshot) = snapshot else {
                    continue;
                };
                if let Some(outcome) = sync_snapshot_to_store(platform, &snapshot) {
                    if outcome.changed {
                        emit_account_tokens_changed(&app, platform, &outcome.account_id);
                    }
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn token(iat: i64, exp: i64) -> String {
        let payload = serde_json::json!({ "iat": iat, "exp": exp });
        let encoded =
            base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(payload.to_string().as_bytes());
        format!("header.{encoded}.sig")
    }

    fn account(uid: &str, iat: i64, exp: i64, status: Option<&str>) -> BuddyAccount {
        serde_json::from_value(serde_json::json!({
            "id": "workbuddy_test",
            "platform": "workbuddy",
            "email": "u@example.com",
            "uid": uid,
            "accessToken": token(iat, exp),
            "refreshToken": "rt-old",
            "expiresAt": exp * 1000,
            "status": status,
            "createdAt": 0,
            "lastUsed": 0
        }))
        .unwrap()
    }

    #[test]
    fn newer_client_token_for_same_uid_is_merged() {
        let stored = account("uid-1", 1_000, 2_000, Some(STATUS_AUTH_REVOKED));
        let mut local = account("uid-1", 3_000, 4_000, None);
        local.refresh_token = Some("rt-new".to_string());
        let merged = merge_client_token(&stored, &local).expect("更新的令牌应合并");
        assert_eq!(merged.access_token, local.access_token);
        assert_eq!(merged.refresh_token.as_deref(), Some("rt-new"));
        assert_eq!(merged.expires_at, local.expires_at);
        assert_eq!(merged.status.as_deref(), Some("normal"));
        assert_eq!(merged.uid, stored.uid);
    }

    #[test]
    fn older_or_other_account_tokens_are_ignored() {
        let stored = account("uid-1", 5_000, 6_000, None);
        let older = account("uid-1", 1_000, 2_000, None);
        assert!(merge_client_token(&stored, &older).is_none());
        let other = account("uid-2", 9_000, 10_000, None);
        assert!(merge_client_token(&stored, &other).is_none());
        let same = account("uid-1", 5_000, 6_000, None);
        assert!(merge_client_token(&stored, &same).is_none());
    }

    #[test]
    fn expiry_unknown_falls_back_to_jwt_claims() {
        let mut stored = account("uid-1", 1_000, 2_000, None);
        stored.expires_at = None;
        let mut local = account("uid-1", 3_000, 4_000, None);
        local.expires_at = None;
        assert!(client_token_is_newer(&stored, &local));
    }

    #[test]
    fn current_target_follows_client_switch_and_keeps_matching_marker() {
        let mut first = account("uid-1", 1_000, 2_000, None);
        first.id = "acc-1".to_string();
        let mut second = account("uid-2", 1_000, 2_000, None);
        second.id = "acc-2".to_string();
        let accounts = vec![first, second];

        // 客户端当前登录 uid-2，而 Kira 当前账号是 acc-1 → 跟随切到 acc-2
        let snapshot = account("uid-2", 3_000, 4_000, None);
        let target = resolve_current_target(&accounts, &snapshot, Some("acc-1")).unwrap();
        assert_eq!(target.account.id, "acc-2");
        assert!(target.current_changed);

        // 标记与客户端身份一致 → 不改当前账号标记
        let snapshot = account("uid-1", 3_000, 4_000, None);
        let target = resolve_current_target(&accounts, &snapshot, Some("acc-1")).unwrap();
        assert_eq!(target.account.id, "acc-1");
        assert!(!target.current_changed);

        // 没有当前账号标记但身份匹配 → 补齐标记
        let snapshot = account("uid-2", 3_000, 4_000, None);
        let target = resolve_current_target(&accounts, &snapshot, None).unwrap();
        assert_eq!(target.account.id, "acc-2");
        assert!(target.current_changed);

        // 客户端账号不在 Kira 库里 → 不处理
        let unknown = account("uid-x", 3_000, 4_000, None);
        assert!(resolve_current_target(&accounts, &unknown, Some("acc-1")).is_none());
    }

    #[test]
    fn client_identity_key_moves_on_uid_or_token_change() {
        let base = account("uid-1", 1_000, 2_000, None);
        let key = client_identity_key(&base);
        let other_uid = account("uid-2", 1_000, 2_000, None);
        assert_ne!(key, client_identity_key(&other_uid));
        let refreshed = account("uid-1", 3_000, 4_000, None);
        assert_ne!(key, client_identity_key(&refreshed));
        assert_eq!(
            key,
            client_identity_key(&account("uid-1", 1_000, 2_000, None))
        );
    }
}
