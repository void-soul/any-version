//! 任务前置的令牌保活（签到 / 成长旅行）。
//!
//! 抽成独立文件的原因：`api/refresh.rs` 在 `scripts/large-file-baseline.json` 的存量白名单里
//! （只许收缩），新增语义不能继续堆在它里面（AUDIT-049）。
//!
//! 背景（2026-12-05 审查发现）：自动签到/旅行直接用账号库里的 `access_token` 发请求，
//! 从不先刷新。后台跑一晚 + 用户没开面板时，令牌一旦过期就整轮 401，
//! 签到侧还会把该账号标记为 `exhausted` 当天不再尝试 —— 明明刷新一下就能救回来。
//! 两个参考实现都做前置刷新：WorkDaddy `daemon.js::performAccountCheckin` 先调
//! `refreshAccountBackupToken(uid)`；参考 D patch 0029 头部注释写明
//! 「停机跨过 token 有效期（关机过夜/容器长期停跑）时先补一次刷新，否则签到必然 401 白跑」。

use crate::commands::buddy::models::{BuddyAccount, BuddyPlatform};
use crate::commands::buddy::api::refresh::{
    do_refresh, last_refresh_ms, refresh_due_at, RefreshOutcome, TokenState,
};
use crate::commands::buddy::api::refresh_concurrency::refresh_transaction_lock;
use crate::commands::buddy::store;

/// 只刷令牌、不查用量（签到/旅行只需要一个新鲜 access token）。
///
/// 与 `refresh_payload_for_account` 的区别：后者会额外打 dosage / payment / userResource
/// 三个请求并落盘用量，任务前置用它等于每轮多打 3 个必不需要的请求。
///
/// 语义：
/// - 令牌未临期且今天已刷过 → 直接返回原账号（零请求）。
/// - 需要刷新 → 在账号级事务锁内重读账号、用最新 refreshToken 刷一次，
///   成功后经 CAS 落盘（磁盘 refreshToken 已被别的路径轮换则保留磁盘新值）。
/// - 刷新失败（网络 / 吊销 / 缺 refreshToken）→ **返回原账号**，不阻断任务：
///   任务本身仍可能用未过期的 access token 成功；真过期会在任务侧得到 401 并按既有逻辑处理。
pub async fn ensure_fresh_access_token(
    platform: BuddyPlatform,
    account: &BuddyAccount,
) -> BuddyAccount {
    let now_ms = chrono::Utc::now().timestamp_millis();
    // 令牌还够用就完全不碰网络：签到/旅行不该为了「保活」额外打请求。
    if !refresh_due_at(account.expires_at, last_refresh_ms(account), now_ms) {
        return account.clone();
    }

    let lease_key = account.uid.clone().unwrap_or_else(|| account.id.clone());
    let transaction = refresh_transaction_lock(&lease_key);
    let _guard = transaction.lock().await;

    // 锁内重读：等锁期间另一条路径可能已轮换并落盘了新 token。
    let latest = store::load_account(platform, &account.id).unwrap_or_else(|| account.clone());
    let expected_refresh = latest.refresh_token.clone();
    if !refresh_due_at(latest.expires_at, last_refresh_ms(&latest), now_ms) {
        // 前一个持有者刚刷过 → 直接用它落盘的结果，不再刷一次。
        return latest;
    }

    let mut tokens = TokenState::from_account(&latest);
    match do_refresh(platform, &latest, &mut tokens).await {
        RefreshOutcome::Ok => {
            let mut next = latest.clone();
            next.access_token = tokens.access.clone();
            next.refresh_token = tokens.refresh.clone();
            next.expires_at = tokens.expires_at;
            next.domain = tokens.domain.clone();
            // 记下刷新成功时间：与主刷新路径同口径，供「每日保活」判据使用。
            let mut raw = next.auth_raw.take().unwrap_or_else(|| serde_json::json!({}));
            if let Some(obj) = raw.as_object_mut() {
                obj.insert("lastRefreshTime".to_string(), serde_json::json!(now_ms));
            }
            next.auth_raw = Some(raw);
            match store::upsert_account_after_refresh(
                platform,
                next,
                expected_refresh.as_deref(),
            ) {
                Ok(saved) => saved,
                Err(error) => {
                    eprintln!(
                        "[Buddy] 任务前置刷新落盘失败（继续用内存中的新令牌）: {}",
                        error
                    );
                    // 落盘失败也要把新令牌交给调用方：本次任务能用就用，
                    // 轮换后的 refreshToken 丢失风险由 CAS 之外的重试路径兜底。
                    let mut fallback = latest.clone();
                    fallback.access_token = tokens.access;
                    fallback.refresh_token = tokens.refresh;
                    fallback.expires_at = tokens.expires_at;
                    fallback.domain = tokens.domain;
                    fallback
                }
            }
        }
        RefreshOutcome::Revoked(error) => {
            eprintln!(
                "[Buddy] 账号 {} 任务前置刷新发现登录态已吊销: {}",
                account.id, error
            );
            account.clone()
        }
        RefreshOutcome::Failed(error) => {
            eprintln!(
                "[Buddy] 账号 {} 任务前置刷新失败（仍用现有令牌尝试）: {}",
                account.id, error
            );
            account.clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account(expires_at: Option<i64>, last_refresh_ms: Option<i64>) -> BuddyAccount {
        serde_json::from_value(serde_json::json!({
            "id": "test", "platform": "workbuddy", "email": "a@b.c",
            "accessToken": "at", "refreshToken": "rt",
            "expiresAt": expires_at,
            "authRaw": { "lastRefreshTime": last_refresh_ms },
            "createdAt": 0, "lastUsed": 0
        }))
        .unwrap()
    }

    #[test]
    fn fresh_token_is_left_untouched() {
        let now = chrono::Utc::now().timestamp_millis();
        // 还有 10 天到期 + 今天刚刷过 → 不该判定为需要刷新
        let acc = account(Some(now + 10 * 24 * 3600 * 1000), Some(now));
        assert!(!refresh_due_at(
            acc.expires_at,
            last_refresh_ms(&acc),
            now
        ));
    }

    #[test]
    fn near_expiry_or_stale_day_requires_refresh() {
        let now = chrono::Utc::now().timestamp_millis();
        // 临期（<1 天）
        let near = account(Some(now + 3600 * 1000), Some(now));
        assert!(refresh_due_at(near.expires_at, last_refresh_ms(&near), now));
        // 已过期
        let expired = account(Some(now - 1000), Some(now));
        assert!(refresh_due_at(
            expired.expires_at,
            last_refresh_ms(&expired),
            now
        ));
        // 到期时间未知（老账号 / 第三方导入）+ 今天已刷过 → 不刷
        // （2026-12-05 修正：未知到期此前每次调用都刷，反复轮换 refresh token）
        let unknown = account(None, Some(now));
        assert!(!refresh_due_at(
            unknown.expires_at,
            last_refresh_ms(&unknown),
            now
        ));
        // 到期未知且从没刷过 → 刷一次换到完整信息
        let never = account(None, None);
        assert!(refresh_due_at(
            never.expires_at,
            last_refresh_ms(&never),
            now
        ));
        // 昨天刷过 → 今天要保活一次
        let yesterday = account(
            Some(now + 10 * 24 * 3600 * 1000),
            Some(now - 36 * 3600 * 1000),
        );
        assert!(refresh_due_at(
            yesterday.expires_at,
            last_refresh_ms(&yesterday),
            now
        ));
    }
}
