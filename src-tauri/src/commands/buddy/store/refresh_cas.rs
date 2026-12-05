//! 刷新路径的落盘 CAS。
//!
//! 抽成独立文件的原因：`store.rs` 在 `scripts/large-file-baseline.json` 的存量白名单里
//! （只许收缩），新增落盘语义不能继续堆在它里面（AUDIT-049）。

use crate::commands::buddy::models::{BuddyAccount, BuddyPlatform};
use crate::commands::buddy::store::{load_account, upsert_account};

/// 刷新路径专用落盘：**只在磁盘上的 refreshToken 仍是我们出发时那一份时才写**（CAS）。
///
/// 2026-12-05 新增。背景：`refresh_payload_for_account` 已在账号级事务锁内重读账号，
/// 但落盘发生在锁外（`usage_commands` 拿到结果后才 `upsert`）。若这期间另一条路径
/// （切号导入 / OAuth 落库 / 2API 凭据刷新）轮换并写入了新 refreshToken，
/// 我们这份旧快照会把新串覆盖掉 —— 上游一旦让旧串失效，账号就只能重新登录。
///
/// 语义：
/// - 磁盘 refreshToken 与 `expected_refresh_token` 一致 → 正常 `upsert_account`。
/// - 不一致（别人已轮换）→ **保留磁盘上的新 token**，只合并非凭据字段后返回，
///   避免"用旧串覆盖新串"。
/// - 磁盘账号不存在 → 按新账号正常落库。
pub fn upsert_account_after_refresh(
    platform: BuddyPlatform,
    account: BuddyAccount,
    expected_refresh_token: Option<&str>,
) -> Result<BuddyAccount, String> {
    let Some(existing) = load_account(platform, &account.id) else {
        return upsert_account(platform, account);
    };
    if existing.refresh_token.as_deref() == expected_refresh_token {
        return upsert_account(platform, account);
    }

    // 磁盘上的 refreshToken 已被别的路径轮换：绝不能覆盖它。
    // 保留磁盘凭据，只把本轮的用量/状态等非凭据字段合并过去。
    eprintln!(
        "[Buddy] 账号 {} 的 refreshToken 已被其它路径轮换，保留磁盘新值（不覆盖）",
        account.id
    );
    let mut merged = account;
    merged.access_token = existing.access_token;
    merged.refresh_token = existing.refresh_token;
    merged.expires_at = existing.expires_at;
    merged.domain = existing.domain;
    merged.auth_raw = existing.auth_raw;
    upsert_account(platform, merged)
}

/// 纯判定（便于单测）：磁盘 refreshToken 与出发时一致才允许覆盖。
pub(super) fn refresh_token_unchanged(disk: Option<&str>, expected: Option<&str>) -> bool {
    disk == expected
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cas_allows_write_only_when_refresh_token_matches() {
        assert!(refresh_token_unchanged(Some("rt-1"), Some("rt-1")));
        assert!(!refresh_token_unchanged(Some("rt-2"), Some("rt-1")));
        // 磁盘已被轮换（Some）而我们手里是 None → 不许覆盖
        assert!(!refresh_token_unchanged(Some("rt-2"), None));
        // 两侧都没有 → 允许（首次落库）
        assert!(refresh_token_unchanged(None, None));
    }
}
