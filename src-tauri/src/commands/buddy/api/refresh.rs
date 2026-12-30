//! 账号用量查询（Kira 不再主动刷新令牌）。
//!
//! 2026-12-29 改动：Kira 彻底去掉对官方 `/auth/token/refresh` 的调用 ——
//! 与官方客户端共用会话时，任一方刷新都会让旧 refreshToken 失效，另一方再用旧串
//! 会被服务端判成 reuse 并吊销整个会话（客户端被踢下线、Kira 401）。
//! 现在只读同步客户端登录文件里的最新令牌（`client_sync`），再查配额/用量。

use super::refresh_concurrency::revoked_marker_can_clear;
pub(super) use super::refresh_merge::{payload_to_account, RefreshPayload};
use super::refresh_renewal::{
    fetch_quota_side_channels, quota_skip_reason, should_skip_quota_requests, token_known_expired,
};
use super::*;

pub use super::refresh_renewal::revoked_cooldown_active;

pub async fn refresh_payload_for_account(
    platform: BuddyPlatform,
    account: &BuddyAccount,
) -> Result<(BuddyAccount, Option<String>), String> {
    // 重读取最新账号并尝试从官方客户端登录文件同步更新的令牌（只读，不发 refresh 请求）。
    let latest = match crate::commands::buddy::store::load_account(platform, &account.id) {
        Some(latest) => latest,
        None => account.clone(),
    };
    let account =
        super::super::client_sync::sync_account_tokens(platform, &latest).unwrap_or(latest);
    let account = &account;

    // 服务端已吊销登录态时的原因，用于置账号状态与界面提示
    let mut auth_revoked: Option<String> = None;
    let now_ms = chrono::Utc::now().timestamp_millis();

    // 死号/已知过期不再白发 3 个积分请求：必然 401（刷新已移除，过期只能靠客户端同步）。
    let skip_quota = should_skip_quota_requests(
        auth_revoked.is_some(),
        token_known_expired(account.expires_at, now_ms),
    );
    let (dosage, payment) = if skip_quota {
        (None, None)
    } else {
        fetch_quota_side_channels(
            platform,
            &account.access_token,
            account.uid.as_deref(),
            account.enterprise_id.as_deref(),
            account.domain.as_deref(),
        )
        .await
    };

    let mut quota_refresh_error: Option<String> = None;
    let user_resource = if skip_quota {
        quota_refresh_error = Some(quota_skip_reason(
            auth_revoked.as_deref(),
            token_known_expired(account.expires_at, now_ms),
        ));
        None
    } else {
        match fetch_quota_resource_for_account(
            platform,
            &account.access_token,
            account.uid.as_deref(),
            account.enterprise_id.as_deref(),
            account.domain.as_deref(),
        )
        .await
        {
            Ok(payload) => Some(payload),
            Err(err) => {
                eprintln!("[Buddy] 查询 user_resource 失败: {}", err);
                if err.starts_with(AUTH_REVOKED_PREFIX) && auth_revoked.is_none() {
                    auth_revoked = Some(err.clone());
                }
                quota_refresh_error = Some(err);
                None
            }
        }
    };

    if let Some(err) = quota_refresh_error.take() {
        let msg = err
            .strip_prefix(AUTH_REVOKED_PREFIX)
            .unwrap_or(&err)
            .to_string();
        quota_refresh_error = Some(msg);
    }

    let dosage_data = dosage.as_ref().and_then(|v| v.get("data"));
    let dosage_notify_code = dosage_data
        .and_then(|d| d.get("dosageNotifyCode"))
        .map(|v| match v {
            Value::String(s) => s.clone(),
            Value::Number(n) => n.to_string(),
            _ => v.to_string(),
        });
    let dosage_notify_zh = dosage_data
        .and_then(|d| d.get("dosageNotifyZh"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());
    let dosage_notify_en = dosage_data
        .and_then(|d| d.get("dosageNotifyEn"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());

    let payment_data = payment.as_ref().and_then(|v| v.get("data"));
    let payment_type = payment_data
        .and_then(|d| {
            d.as_str().map(|s| s.to_string()).or_else(|| {
                d.get("paymentType")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
            })
        })
        .or_else(|| account.payment_type.clone());

    let mut combined_quota = account
        .quota_raw
        .as_ref()
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    if let Some(d) = &dosage {
        combined_quota.insert("dosage".to_string(), d.clone());
    }
    if let Some(p) = &payment {
        combined_quota.insert("payment".to_string(), p.clone());
    }
    if let Some(r) = &user_resource {
        combined_quota.insert("userResource".to_string(), r.clone());
    }

    let quota_raw = if combined_quota.is_empty() {
        account.quota_raw.clone()
    } else {
        Some(Value::Object(combined_quota))
    };

    let final_email =
        normalize_non_empty(Some(account.email.as_str())).unwrap_or_else(|| account.email.clone());

    // 登录态被吊销 → 落成账号状态，界面据此显示"需重新登录"、调度器据此跳过。
    // 清除条件仍然是「本轮真的成功过」（对齐参考 D #490：临时失败不修改标记）。
    let observed_success = revoked_marker_can_clear(false, user_resource.is_some());
    let (status, status_reason) = match (&auth_revoked, account.status.as_deref()) {
        (Some(msg), _) => (
            Some(STATUS_AUTH_REVOKED.to_string()),
            Some(
                msg.strip_prefix(AUTH_REVOKED_PREFIX)
                    .unwrap_or(msg)
                    .to_string(),
            ),
        ),
        (None, Some(prev)) if prev == STATUS_AUTH_REVOKED && observed_success => {
            (Some("normal".to_string()), None)
        }
        (None, _) => (account.status.clone(), account.status_reason.clone()),
    };

    let payload = RefreshPayload {
        email: final_email,
        uid: account.uid.clone(),
        nickname: account.nickname.clone(),
        enterprise_id: account.enterprise_id.clone(),
        enterprise_name: account.enterprise_name.clone(),
        access_token: account.access_token.clone(),
        refresh_token: account.refresh_token.clone(),
        token_type: account.token_type.clone(),
        expires_at: account.expires_at,
        domain: account.domain.clone(),
        plan_type: account.plan_type.clone(),
        dosage_notify_code,
        dosage_notify_zh,
        dosage_notify_en,
        payment_type,
        quota_raw,
        profile_raw: account.profile_raw.clone(),
        usage_raw: user_resource,
        status,
        status_reason,
    };

    let next = payload_to_account(platform, payload, Some(account));
    Ok((next, quota_refresh_error))
}

/// 用裸 token 构建账号（拉取资料 + 用量），参考 `build_payload_from_token`
pub async fn build_payload_from_token(
    platform: BuddyPlatform,
    access_token: &str,
) -> Result<BuddyAccount, String> {
    let client = build_client()?;
    let url = format!("{}{}/accounts", api_endpoint(platform), API_PREFIX);

    let resp = request_headers::accounts_request(&client, &url, platform, access_token)
        .send()
        .await
        .map_err(|e| format!("请求 accounts 失败: {}", e))?;

    let body: Value = resp
        .json()
        .await
        .map_err(|e| format!("解析 accounts 响应失败: {}", e))?;

    let accounts = body
        .get("data")
        .and_then(|d| d.get("accounts"))
        .and_then(|a| a.as_array());

    let account_data = accounts
        .and_then(|arr| {
            arr.iter().find(|a| {
                a.get("lastLogin")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false)
            })
        })
        .or_else(|| accounts.and_then(|arr| arr.first()))
        .cloned()
        .unwrap_or(json!({}));

    let uid = account_data
        .get("uid")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let nickname = account_data
        .get("nickname")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let email = account_data
        .get("email")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let enterprise_id = account_data
        .get("enterpriseId")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());
    let enterprise_name = account_data
        .get("enterpriseName")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());

    let dosage = fetch_dosage_notify(
        platform,
        access_token,
        uid.as_deref(),
        enterprise_id.as_deref(),
        None,
    )
    .await
    .ok();
    let payment = fetch_payment_type(
        platform,
        access_token,
        uid.as_deref(),
        enterprise_id.as_deref(),
        None,
    )
    .await
    .ok();
    let user_resource = fetch_user_resource_with_access_token_default(
        platform,
        access_token,
        uid.as_deref(),
        enterprise_id.as_deref(),
        None,
    )
    .await
    .ok();

    let dosage_data = dosage.as_ref().and_then(|v| v.get("data"));
    let dosage_notify_code = dosage_data
        .and_then(|d| d.get("dosageNotifyCode"))
        .map(|v| match v {
            Value::String(s) => s.clone(),
            Value::Number(n) => n.to_string(),
            _ => v.to_string(),
        });
    let dosage_notify_zh = dosage_data
        .and_then(|d| d.get("dosageNotifyZh"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());
    let dosage_notify_en = dosage_data
        .and_then(|d| d.get("dosageNotifyEn"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());

    let payment_data = payment.as_ref().and_then(|v| v.get("data"));
    let payment_type = payment_data.and_then(|d| {
        d.as_str().map(|s| s.to_string()).or_else(|| {
            d.get("paymentType")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
        })
    });

    let mut combined_quota = serde_json::Map::new();
    if let Some(payload) = dosage.as_ref() {
        combined_quota.insert("dosage".to_string(), payload.clone());
    }
    if let Some(payload) = payment.as_ref() {
        combined_quota.insert("payment".to_string(), payload.clone());
    }
    if let Some(payload) = user_resource.as_ref() {
        combined_quota.insert("userResource".to_string(), payload.clone());
    }
    let quota_raw = if combined_quota.is_empty() {
        None
    } else {
        Some(Value::Object(combined_quota))
    };

    // uid / email 全空时不要落库：派生 id 只能退化成 `{platform}_user`，
    // 多个这种账号会互相覆盖，而且缺 uid 的账号上游根本用不了（X-User-Id）。
    if uid.is_none() && email.trim().is_empty() {
        return Err(
            "接口未返回账号信息（uid / email 均为空）：token 可能无效，或 /v2/plugin/accounts 契约变了"
                .to_string(),
        );
    }

    let email_final = if email.is_empty() {
        nickname
            .clone()
            .or_else(|| uid.clone())
            .unwrap_or_else(|| "unknown".to_string())
    } else {
        email
    };

    let now = chrono::Utc::now().timestamp();
    Ok(BuddyAccount {
        // id 由 store::upsert_account 按 uid/email 派生（{platform}_{md5}）
        id: String::new(),
        platform: platform.as_str().to_string(),
        email: email_final,
        uid,
        nickname,
        enterprise_id,
        enterprise_name,
        tags: None,
        access_token: access_token.to_string(),
        refresh_token: None,
        token_type: Some("Bearer".to_string()),
        expires_at: None,
        domain: None,
        plan_type: None,
        dosage_notify_code,
        dosage_notify_zh,
        dosage_notify_en,
        payment_type,
        quota_raw,
        usage_raw: user_resource,
        profile_raw: Some(account_data),
        status: Some("normal".to_string()),
        status_reason: None,
        quota_query_last_error: None,
        quota_query_last_error_at: None,
        usage_updated_at: Some(now),
        last_checkin_time: None,
        checkin_streak: 0,
        checkin_rewards: None,
        auth_raw: None,
        expiry_times: Default::default(),
        created_at: 0,
        last_used: 0,
    })
}
