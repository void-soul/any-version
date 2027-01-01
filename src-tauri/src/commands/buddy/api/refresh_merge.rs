//! 刷新结果 → 账号的合并逻辑（纯函数）。
//!
//! 抽成独立文件的原因：`api/refresh.rs` 在 `scripts/large-file-baseline.json` 的存量白名单里
//! （只许收缩），2026-12-05 续期域改动后它超了基线，这段与续期语义无关的合并逻辑搬出来
//! 正好把额度让给「跳过死号 / 失败可见性」这些新语义（AUDIT-049）。

use chrono;
use serde_json::Value;

use crate::commands::buddy::models::{BuddyAccount, BuddyPlatform};

/// 账号资料 + 用量刷新结果（合并进账号）
#[derive(Debug, Clone)]
pub struct RefreshPayload {
    pub email: String,
    pub uid: Option<String>,
    pub nickname: Option<String>,
    pub enterprise_id: Option<String>,
    pub enterprise_name: Option<String>,
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub token_type: Option<String>,
    pub expires_at: Option<i64>,
    pub domain: Option<String>,
    pub plan_type: Option<String>,
    pub dosage_notify_code: Option<String>,
    pub dosage_notify_zh: Option<String>,
    pub dosage_notify_en: Option<String>,
    pub payment_type: Option<String>,
    pub quota_raw: Option<Value>,
    pub profile_raw: Option<Value>,
    pub usage_raw: Option<Value>,
    pub status: Option<String>,
    pub status_reason: Option<String>,
}

pub(super) fn payload_to_account(
    platform: BuddyPlatform,
    p: RefreshPayload,
    base: Option<&BuddyAccount>,
) -> BuddyAccount {
    let now = chrono::Utc::now().timestamp();
    BuddyAccount {
        id: base.map(|b| b.id.clone()).unwrap_or_default(),
        platform: platform.as_str().to_string(),
        email: p.email,
        uid: p.uid,
        nickname: p.nickname,
        enterprise_id: p.enterprise_id,
        enterprise_name: p.enterprise_name,
        tags: base.and_then(|b| b.tags.clone()),
        access_token: p.access_token,
        refresh_token: p.refresh_token,
        token_type: p.token_type,
        expires_at: p.expires_at,
        domain: p.domain,
        plan_type: p.plan_type,
        dosage_notify_code: p.dosage_notify_code,
        dosage_notify_zh: p.dosage_notify_zh,
        dosage_notify_en: p.dosage_notify_en,
        payment_type: p.payment_type,
        quota_raw: p.quota_raw,
        profile_raw: p.profile_raw,
        status: p.status,
        status_reason: p.status_reason,
        quota_query_last_error: None,
        quota_query_last_error_at: None,
        usage_updated_at: p
            .usage_raw
            .is_some()
            .then_some(now)
            .or_else(|| base.and_then(|b| b.usage_updated_at)),
        usage_raw: p
            .usage_raw
            .or_else(|| base.and_then(|b| b.usage_raw.clone())), // 失败仍保留旧数据供展示
        last_checkin_time: base.and_then(|b| b.last_checkin_time),
        checkin_streak: base.map(|b| b.checkin_streak).unwrap_or(0),
        checkin_rewards: base.and_then(|b| b.checkin_rewards.clone()),
        auth_raw: base.and_then(|b| b.auth_raw.clone()),
        expiry_times: base.map(|b| b.expiry_times.clone()).unwrap_or_default(),
        created_at: base.map(|b| b.created_at).unwrap_or(now),
        last_used: base.map(|b| b.last_used).unwrap_or(now),
    }
}
