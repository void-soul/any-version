//! 续期判定辅助（纯函数）。
//!
//! 2026-12-29 起 Kira 不再主动刷新令牌，原先的账号级刷新租约/事务锁已无调用方，
//! 只保留「吊销标记能否清除」的纯判定。

/// 纯判定（便于单测）：本轮是否**真的成功过**，用于决定能否清除 `auth_revoked` 标记。
///
/// 原实现只要本轮没观察到吊销就清成 `normal`，包括网络故障 / 5xx 这类"没看到"的情况 ——
/// 一次网络抖动就会抹掉有效的吊销标记，自动签到/旅行随即恢复并继续撞 401。
/// 对齐参考 D #490「非 401 的临时失败不修改标记」。
pub(super) fn revoked_marker_can_clear(refreshed: bool, quota_ok: bool) -> bool {
    refreshed || quota_ok
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transient_failure_never_clears_revoked_marker() {
        // 什么都没成功（网络故障 / 5xx）→ 不许清标记
        assert!(!revoked_marker_can_clear(false, false));
        // 刷新成功或配额成功 → 之前的吊销结论作废
        assert!(revoked_marker_can_clear(true, false));
        assert!(revoked_marker_can_clear(false, true));
        assert!(revoked_marker_can_clear(true, true));
    }
}
