//! 2API 令牌的保活窗口（对齐参考 D `0058-keepalive-near-expiry.patch`）。
//!
//! 我们原先只有「到期前 60 秒才刷」+「`expiresAt<=0` 永不刷」，两个问题：
//! - 60s 窗口太窄：一次 refresh 会同时轮换 refresh token，只在最后 60 秒刷等于
//!   「平时完全不动 RT」，一个 60 天有效期的号会连续 ~57 天不轮换；
//!   上游对 RT 的服务端有效期/撤销策略不公开，长期不轮换的风险不可控。
//! - `expiresAt<=0`（管理端导入 / 老格式）**永久不续期**：这类号迟早整片 401。
//!
//! 参考侧的三条闸门（`keepaliveRefreshWindow` / `keepaliveMaxRefreshAge` /
//! `keepaliveUnknownExpiryGap`）：
//! 1. **72h 窗口**：到期前 72 小时就刷；
//! 2. **14 天最大刷新年龄**：AT 还很久但 auth 文件 15 天没写过 → 刷（RT 至少 14 天轮换一次）；
//! 3. **未知到期 24h 节流**：`expiresAt<=0` 按「上次刷新 + 24h」兜底 ——
//!    直接沿用「恒真」等于每轮全刷，闸门失效。
//!
//! 「上次刷新时间」用 auth 文件 mtime 近似（参考侧同口径）：任何一次刷新都会原子重写
//! 该文件；非刷新的写入也会前移 mtime，那只会推迟轮换、不会跳过 72h 到期闸门。
//!
//! 抽成独立文件的原因：`twoapi/credentials.rs` 已有 684 行，新语义要能单独单测（AUDIT-049）。

use std::time::SystemTime;

/// 提前这么多毫秒就认为需要刷新（到期瞬间才刷会撞上服务端拒绝）。
pub const REFRESH_SKEW_MS: i64 = 60_000;

/// 当前 epoch 毫秒。
pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// token 是否需要刷新。
///
/// `expires_at_ms <= 0` 表示登录态里没有过期时间（老格式/明文），此时不猜、不刷。
pub fn needs_refresh(expires_at_ms: i64, now_ms: i64, skew_ms: i64) -> bool {
    if expires_at_ms <= 0 {
        return false;
    }
    now_ms + skew_ms >= expires_at_ms
}

/// 到期前这么久就认为该刷新（参考 `keepaliveRefreshWindow = 72h`）。
pub const KEEPALIVE_WINDOW_MS: i64 = 72 * 60 * 60 * 1000;

/// 即使 AT 还很久，也至少每这么久刷新一次（参考 `keepaliveMaxRefreshAge = 14d`）。
pub const KEEPALIVE_MAX_AGE_MS: i64 = 14 * 24 * 60 * 60 * 1000;

/// 到期未知（`expiresAt<=0`）的兜底刷新间隔（参考 `keepaliveUnknownExpiryGap = 24h`）。
pub const KEEPALIVE_UNKNOWN_GAP_MS: i64 = 24 * 60 * 60 * 1000;

/// 本轮是否该刷新。
///
/// `last_write_ms` = auth 文件 mtime（毫秒）；拿不到时传 `None`。
pub fn keepalive_due(expires_at_ms: i64, last_write_ms: Option<i64>, now_ms: i64) -> bool {
    // 1) 硬临期（60s skew）：马上要过期，必须刷
    if needs_refresh(expires_at_ms, now_ms, REFRESH_SKEW_MS) {
        return true;
    }
    let known_expiry = expires_at_ms > 0;
    // 2) 72h 窗口
    if known_expiry && expires_at_ms - now_ms <= KEEPALIVE_WINDOW_MS {
        return true;
    }
    match last_write_ms.filter(|value| *value > 0) {
        Some(last) => {
            let age = now_ms.saturating_sub(last);
            // 3) 14 天最大刷新年龄：强制轮换 RT
            if age >= KEEPALIVE_MAX_AGE_MS {
                return true;
            }
            // 4) 到期未知：24h 节流（否则等于每轮全刷）
            !known_expiry && age >= KEEPALIVE_UNKNOWN_GAP_MS
        }
        // 到期未知且拿不到 mtime：刷一次换到真实到期，否则这类号永久不续期
        None => !known_expiry,
    }
}

/// 用 auth 文件 mtime 近似「上次刷新时间」再判是否该保活。
///
/// 调用方不必自己把 `SystemTime` 换算成毫秒 —— 那段换算在两个调用点各写一遍必然漂移。
pub fn keepalive_due_with_mtime(
    expires_at_ms: i64,
    mtime: Option<SystemTime>,
    now_ms: i64,
) -> bool {
    let last_write_ms = mtime
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64);
    keepalive_due(expires_at_ms, last_write_ms, now_ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: i64 = 60 * 60 * 1000;
    const DAY: i64 = 24 * HOUR;

    #[test]
    fn near_expiry_within_72h_is_refreshed() {
        let now = 1_792_728_000_000i64;
        // 还有 71 小时 → 刷
        assert!(keepalive_due(now + 71 * HOUR, Some(now), now));
        // 还有 73 小时 + 今天刚刷过 → 不刷（14 天年龄也未到）
        assert!(!keepalive_due(now + 73 * HOUR, Some(now), now));
        // 60 天有效期 + 今天刷过 → 不刷（旧的 60s 判据同样不刷）
        assert!(!keepalive_due(now + 60 * DAY, Some(now), now));
    }

    #[test]
    fn max_refresh_age_forces_rotation_after_14_days() {
        let now = 1_792_728_000_000i64;
        // AT 还有 60 天，但 15 天没刷过 → 刷（RT 至少 14 天轮换一次）
        assert!(keepalive_due(now + 60 * DAY, Some(now - 15 * DAY), now));
        // 13 天 → 不刷
        assert!(!keepalive_due(now + 60 * DAY, Some(now - 13 * DAY), now));
    }

    #[test]
    fn unknown_expiry_is_throttled_to_once_a_day() {
        let now = 1_792_728_000_000i64;
        // expiresAt=0：23 小时前刷过 → 不刷（修复「永久不续期」的同时不每轮全刷）
        assert!(!keepalive_due(0, Some(now - 23 * HOUR), now));
        // 25 小时前 → 刷
        assert!(keepalive_due(0, Some(now - 25 * HOUR), now));
        // 拿不到 mtime → 刷一次换到真实到期
        assert!(keepalive_due(0, None, now));
        assert!(keepalive_due(-1, None, now));
    }

    #[test]
    fn already_expired_always_refreshes() {
        let now = 1_792_728_000_000i64;
        assert!(keepalive_due(now - 1_000, Some(now), now));
        assert!(keepalive_due(now + 30_000, Some(now), now), "60s skew 内必刷");
    }

    #[test]
    fn token_refresh_is_decided_with_a_skew_margin() {
        // 到期前 60s 就要刷新：否则请求正好卡在过期瞬间发出，服务端会拒
        let now = 1_000_000_000_000i64;
        assert!(needs_refresh(now + 30_000, now, 60_000), "临近过期应刷新");
        assert!(!needs_refresh(now + 120_000, now, 60_000), "还很新不用刷");
        assert!(needs_refresh(now - 1_000, now, 60_000), "已过期必须刷");
        assert!(
            !needs_refresh(0, now, 60_000),
            "没有过期时间就别乱刷（明文/老格式登录态）"
        );
    }

    #[test]
    fn mtime_wrapper_matches_explicit_millis() {
        let now = 1_792_728_000_000i64;
        let mtime = SystemTime::UNIX_EPOCH + std::time::Duration::from_millis(now as u64);
        assert_eq!(
            keepalive_due_with_mtime(0, Some(mtime), now),
            keepalive_due(0, Some(now), now)
        );
        // 拿不到 mtime 与传 None 等价
        assert_eq!(
            keepalive_due_with_mtime(0, None, now),
            keepalive_due(0, None, now)
        );
    }
}
