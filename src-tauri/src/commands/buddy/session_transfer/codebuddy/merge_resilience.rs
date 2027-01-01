//! 会话复制的 transient 重试。
//!
//! 参考侧 WorkDaddy `daemon.js` 的 auto-copy job：每个会话复制失败时先判是否 transient，
//! 是则按 `[350, 700, 1200]` 毫秒最多重试 3 次（非 transient 立即抛错）。
//! `transientCodes = {EBUSY, EPERM, EACCES, ENOENT, SQLITE_BUSY, SQLITE_LOCKED}`，
//! 外加文案正则（会话文件/记录正在变化、源/目标会话正在变化、会话文件/备份校验失败）。
//!
//! 我们原先**一次失败就整条 `return Err`**，而 Windows 上客户端仍在刷盘时
//! `os error 32/33/5` 极常见 —— 一条会话占用就把整次切号合并打断。
//!
//! 抽成独立文件的原因：`session_transfer/codebuddy/merge.rs` 只做合并编排，
//! 重试策略与判定要能单独单测（AUDIT-049：新文件必须 < 500 行）。

use std::time::Duration;

/// 重试节奏（毫秒），与参考侧逐字一致。
pub(super) const COPY_RETRY_DELAYS_MS: [u64; 3] = [350, 700, 1200];

/// 错误是否属于「等一下再试就可能成功」。
///
/// 我们的复制层把 `std::io::Error` format 成了中文文案 + `error={}`（含 `os error N`），
/// 所以这里同时认三类信号：
/// 1. 参考侧的 code 名（`EBUSY` / `EPERM` / `EACCES` / `ENOENT` / `SQLITE_BUSY` / `SQLITE_LOCKED`）；
/// 2. Windows / POSIX 的 `os error N` 原文（5=拒绝访问、32=被占用、33=锁冲突、2=找不到）；
/// 3. 参考侧的文案正则（"正在变化" / "校验失败" / SQLite 锁）。
///
/// 判为 transient 只是**多试三次**（合计最多 ~2.25 秒），永久性权限问题照旧失败。
pub(super) fn is_transient_copy_error(message: &str) -> bool {
    let lower = message.to_lowercase();
    const CODES: [&str; 6] = [
        "ebusy",
        "eperm",
        "eacces",
        "enoent",
        "sqlite_busy",
        "sqlite_locked",
    ];
    if CODES.iter().any(|code| lower.contains(code)) {
        return true;
    }
    // io::Error 的 Display 形如 "拒绝访问 (os error 5)"
    const OS_ERRORS: [&str; 5] = [
        "os error 2",
        "os error 5",
        "os error 32",
        "os error 33",
        "os error 145",
    ];
    if OS_ERRORS.iter().any(|code| lower.contains(code)) {
        return true;
    }
    const PHRASES: [&str; 7] = [
        "正在变化",
        "校验失败",
        "database is locked",
        "database table is locked",
        "another program is using",
        "being used by another process",
        "sharing violation",
    ];
    PHRASES.iter().any(|phrase| lower.contains(phrase))
}

/// 带 transient 重试地执行一次复制/替换操作。
///
/// 非 transient 错误立即返回（不浪费时间）；transient 错误按 [`COPY_RETRY_DELAYS_MS`]
/// 最多重试 3 次，每次重试前重新执行 `op`（参考侧注释：重试要读**新快照**，不能接受已变化的字节）。
pub(super) fn with_copy_retry<T>(
    label: &str,
    mut op: impl FnMut() -> Result<T, String>,
) -> Result<T, String> {
    let mut attempt = 0usize;
    loop {
        match op() {
            Ok(value) => return Ok(value),
            Err(error) => {
                if attempt >= COPY_RETRY_DELAYS_MS.len() || !is_transient_copy_error(&error) {
                    return Err(error);
                }
                let delay = COPY_RETRY_DELAYS_MS[attempt];
                attempt += 1;
                eprintln!(
                    "[Buddy SessionTransfer] {} 暂未完成，{}ms 后重试 attempt={}: {}",
                    label, delay, attempt, error
                );
                std::thread::sleep(Duration::from_millis(delay));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn transient_signals_match_the_reference_set() {
        for message in [
            "EBUSY: resource busy",
            "operation not permitted (EPERM)",
            "permission denied (EACCES)",
            "no such file or directory (ENOENT)",
            "SQLITE_BUSY: database is locked",
            "SQLITE_LOCKED",
            "复制会话文件失败: from=a, to=b, error=拒绝访问 (os error 5)",
            "提交会话目录失败: error=另一个程序正在使用此文件 (os error 32)",
            "暂存旧会话目录失败: error=锁冲突 (os error 33)",
            "会话文件正在变化",
            "会话备份校验失败",
        ] {
            assert!(
                is_transient_copy_error(message),
                "应判为 transient: {}",
                message
            );
        }
    }

    #[test]
    fn permanent_errors_are_not_retried() {
        for message in [
            "拒绝复制符号链接: /x/y",
            "不支持的会话文件类型: /x/y",
            "磁盘空间不足",
            "目标会话路径不是目录: /x/y",
            "序列化工作区索引失败: expected value",
        ] {
            assert!(!is_transient_copy_error(message), "不该重试: {}", message);
        }
    }

    #[test]
    fn transient_failures_retry_three_times_then_give_up() {
        // 一直 transient → 尝试 1 + 3 次重试 = 4 次后失败
        let calls = Cell::new(0);
        let result: Result<(), String> = with_copy_retry("t", || {
            calls.set(calls.get() + 1);
            Err("EBUSY".to_string())
        });
        assert!(result.is_err());
        assert_eq!(calls.get(), 1 + COPY_RETRY_DELAYS_MS.len());

        // 第二次就成功 → 只多试一次
        let calls = Cell::new(0);
        let result = with_copy_retry("t", || {
            calls.set(calls.get() + 1);
            if calls.get() < 2 {
                Err("os error 32".to_string())
            } else {
                Ok(())
            }
        });
        assert!(result.is_ok());
        assert_eq!(calls.get(), 2);
    }

    #[test]
    fn permanent_failure_is_not_retried_at_all() {
        let calls = Cell::new(0);
        let result: Result<(), String> = with_copy_retry("t", || {
            calls.set(calls.get() + 1);
            Err("磁盘空间不足".to_string())
        });
        assert!(result.is_err());
        assert_eq!(calls.get(), 1);
    }
}
