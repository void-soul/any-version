//! 任务前置的令牌同步（签到 / 成长旅行）。
//!
//! 2026-12-29 改动：Kira 不再主动刷新令牌 —— 仅从官方客户端登录文件只读同步最新令牌。
//! 客户端刷新过就自动跟随；账号令牌过期且客户端没刷新时，任务会拿到 401 并按既有逻辑处理。

use crate::commands::buddy::client_sync::sync_account_tokens_and_persist;
use crate::commands::buddy::models::{BuddyAccount, BuddyPlatform};

/// 只读同步客户端令牌（不查用量、不发任何刷新请求）。
pub async fn ensure_fresh_access_token(
    platform: BuddyPlatform,
    account: &BuddyAccount,
) -> BuddyAccount {
    sync_account_tokens_and_persist(platform, account)
}
