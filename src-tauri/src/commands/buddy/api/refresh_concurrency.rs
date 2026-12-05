//! 账号级令牌刷新并发原语。
//!
//! 抽成独立文件的原因：`api/refresh.rs` 在 `scripts/large-file-baseline.json` 的
//! 存量白名单里（只许收缩），新增并发语义不能继续堆在它里面（AUDIT-049）。

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};

/// 每个账号同一时刻只允许一个刷新在飞（对齐 hub `wb_accounts.py::_refresh_lock`）。
///
/// 理由见 hub 的注释：上游会轮换 refresh token，两个并发刷新里第二个用的是"已被消费"的串。
/// 我们这边并发来源很实在：面板「刷新全部」+ 托盘定时查询 + 用量页手动查询可以同时打到同一个账号。
///
/// **2026-12-05 修正**：原先这把锁只包住 `do_refresh` 这一次 HTTP，落盘在锁外，
/// 于是「读取账号 → 刷新 → 落盘」不是原子的，并发下会丢刚轮换的新 refreshToken：
/// - 时序 A：A 刷新拿到 RT1 → B 拿锁用旧 RT0 再刷一次（上游若已让 RT0 失效 → `invalid_grant`
///   → B 给账号打 `auth_revoked`）→ A 落盘 RT1、B 后落盘 RT0+auth_revoked ⇒ 新 token 丢失。
/// - 时序 B：B 没拿到租约直接用旧 AT 查配额 → A 落盘 RT1 → B 配额成功后仍 `upsert`
///   自己的旧快照 ⇒ RT1 被 RT0 覆盖。
///
/// 现在改为**账号级事务锁**（[`refresh_transaction_lock`]）：整段「读账号 → 刷新 → 落盘」
/// 持有同一把锁，且落盘前用 `store::upsert_account_after_refresh` 做 CAS。
pub(super) fn refresh_inflight() -> &'static Mutex<HashSet<String>> {
    static INFLIGHT: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    INFLIGHT.get_or_init(|| Mutex::new(HashSet::new()))
}

/// 非阻塞租约：拿到才能刷；拿不到说明同一账号已有刷新在飞，本轮直接跳过。
pub(super) struct RefreshLease(String);

impl Drop for RefreshLease {
    fn drop(&mut self) {
        if let Ok(mut set) = refresh_inflight().lock() {
            set.remove(&self.0);
        }
    }
}

pub(super) fn try_refresh_lease(key: &str) -> Option<RefreshLease> {
    let mut set = refresh_inflight().lock().ok()?;
    if !set.insert(key.to_string()) {
        return None;
    }
    Some(RefreshLease(key.to_string()))
}

/// 账号级刷新事务锁：把「读账号 → 刷新 → 落盘」串成一段，持锁期间其它路径不能插进来。
///
/// 与 [`try_refresh_lease`] 的区别：租约是「非阻塞、拿不到就跳过」，
/// 事务是「阻塞等待、拿不到就等前一个完成」—— 后到的路径因此能拿到前一个刚轮换的新 token，
/// 而不是用自己快照里的旧 refreshToken 再刷一次（那会命中 `invalid_grant`，把好号判死）。
pub(super) fn refresh_transaction_lock(key: &str) -> std::sync::Arc<tokio::sync::Mutex<()>> {
    static LOCKS: OnceLock<Mutex<HashMap<String, std::sync::Arc<tokio::sync::Mutex<()>>>>> =
        OnceLock::new();
    let map = LOCKS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = map.lock().unwrap_or_else(|e| e.into_inner());
    guard
        .entry(key.to_string())
        .or_insert_with(|| std::sync::Arc::new(tokio::sync::Mutex::new(())))
        .clone()
}

/// 纯判定（便于单测）：本轮是否**真的成功过**，用于决定能否清除 `auth_revoked` 标记。
///
/// 2026-12-05 修正：原实现只要本轮没观察到吊销就清成 `normal`，包括网络故障 / 5xx /
/// 租约没拿到这类"没看到"的情况 —— 一次网络抖动就抹掉有效的吊销标记，
/// 自动签到/旅行随即恢复并继续撞 401。对齐参考 D #490「非 401 的临时失败不修改标记」。
pub(super) fn revoked_marker_can_clear(refreshed: bool, quota_ok: bool) -> bool {
    refreshed || quota_ok
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lease_excludes_concurrent_holder_and_releases_on_drop() {
        let key = "lease-test-uid";
        let first = try_refresh_lease(key).expect("首个租约应拿到");
        assert!(try_refresh_lease(key).is_none(), "同账号第二个租约必须拿不到");
        drop(first);
        let again = try_refresh_lease(key).expect("释放后应能再拿");
        drop(again);
    }

    #[tokio::test]
    async fn transaction_lock_is_shared_per_account_and_distinct_across_accounts() {
        let a1 = refresh_transaction_lock("uid-a");
        let a2 = refresh_transaction_lock("uid-a");
        let b = refresh_transaction_lock("uid-b");
        assert!(std::sync::Arc::ptr_eq(&a1, &a2), "同账号必须是同一把锁");
        assert!(!std::sync::Arc::ptr_eq(&a1, &b), "不同账号必须互不阻塞");

        // 持锁期间同账号的第二次获取要等待，而不是拿到第二把锁。
        let guard = a1.lock().await;
        assert!(a2.try_lock().is_err(), "同账号并发必须被挡住");
        drop(guard);
        assert!(a2.try_lock().is_ok(), "释放后同账号应可继续");
    }

    #[test]
    fn transient_failure_never_clears_revoked_marker() {
        // 什么都没成功（网络故障 / 5xx / 租约没拿到）→ 不许清标记
        assert!(!revoked_marker_can_clear(false, false));
        // 刷新成功或配额成功 → 之前的吊销结论作废
        assert!(revoked_marker_can_clear(true, false));
        assert!(revoked_marker_can_clear(false, true));
        assert!(revoked_marker_can_clear(true, true));
    }
}
