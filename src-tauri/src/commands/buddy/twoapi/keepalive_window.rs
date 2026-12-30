//! 2API 公共时间辅助。
//!
//! 2026-12-29 起 Kira 不再主动刷新令牌，原先的保活窗口判据已移除，只保留 `now_ms`。

use std::time::SystemTime;

/// 当前 epoch 毫秒。
pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
