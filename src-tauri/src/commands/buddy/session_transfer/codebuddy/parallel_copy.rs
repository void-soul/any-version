//! 会话复制的有界并发闸（对齐 WorkDaddy `daemon.js:6705-6713` 的并发 4）。
//!
//! 参考侧语义：`concurrency = Math.min(4, Math.max(1, job.plan.length))` ——
//! 共享游标 + N 个 worker 拉任务；同一 lineage 由 `sessionCopyLocks` 串行，
//! **并发只并行不同会话**，单会话失败重试在 worker 内（`retryDelays = [350, 700, 1200]`）。
//!
//! 我们这里同理：每个任务是一对「源目录 → 目标目录」，批内目标名唯一、任务互不重叠；
//! 单次复制的 transient 重试仍由调用方的 `with_copy_retry` 负责（并发闸只管同时最多几个在跑）。
//!
//! 抽成独立文件的原因：`shared_storage.rs` / `merge.rs` 都要用，且新语义必须可单测
//! （AUDIT-049：新文件必须 < 500 行）。

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

/// 并发上限（与参考侧一致：4）。
pub(super) const COPY_CONCURRENCY: usize = 4;

/// 把一批互不重叠的任务放到最多 [`COPY_CONCURRENCY`] 个线程里跑，**按输入顺序**返回结果。
///
/// `run` 必须只依赖任务本身（不得共享可变状态）—— 并发闸只保证「同时最多 4 个在跑」，
/// 不保证执行顺序；结果按输入下标回填，调用方看到的顺序与串行一致。
pub(super) fn run_bounded<T, R, F>(jobs: Vec<T>, run: F) -> Vec<R>
where
    T: Sync,
    R: Send,
    F: Fn(&T) -> R + Sync,
{
    let total = jobs.len();
    if total == 0 {
        return Vec::new();
    }
    let workers = COPY_CONCURRENCY.min(total).max(1);
    if workers == 1 {
        return jobs.iter().map(&run).collect();
    }
    eprintln!(
        "[Buddy 并发闸] 复制任务 {} 个，并发 worker {} 个（上限 {}）",
        total, workers, COPY_CONCURRENCY
    );

    let next = AtomicUsize::new(0);
    let slots: Mutex<Vec<Option<R>>> = Mutex::new((0..total).map(|_| None).collect());
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| loop {
                let index = next.fetch_add(1, Ordering::Relaxed);
                if index >= total {
                    break;
                }
                let value = run(&jobs[index]);
                if let Ok(mut guard) = slots.lock() {
                    guard[index] = Some(value);
                }
            });
        }
    });

    let results = slots
        .into_inner()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    results
        .into_iter()
        .map(|slot| slot.expect("并发闸：每个任务都必须回填结果"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn results_follow_input_order() {
        let jobs: Vec<usize> = (0..20).collect();
        let results = run_bounded(jobs, |job| job * 10);
        assert_eq!(results, (0..20).map(|job| job * 10).collect::<Vec<_>>());
    }

    #[test]
    fn never_exceeds_the_gate() {
        let running = AtomicUsize::new(0);
        let peak = AtomicUsize::new(0);
        let jobs: Vec<usize> = (0..32).collect();
        let results = run_bounded(jobs, |job| {
            let now = running.fetch_add(1, Ordering::SeqCst) + 1;
            peak.fetch_max(now, Ordering::SeqCst);
            std::thread::sleep(std::time::Duration::from_millis(2));
            running.fetch_sub(1, Ordering::SeqCst);
            *job
        });
        assert_eq!(results.len(), 32);
        assert!(
            peak.load(Ordering::SeqCst) <= COPY_CONCURRENCY,
            "同时在跑的数量超过了并发闸：{}",
            peak.load(Ordering::SeqCst)
        );
    }

    #[test]
    fn empty_and_single_batches_are_trivial() {
        assert!(run_bounded(Vec::<usize>::new(), |job| *job).is_empty());
        assert_eq!(run_bounded(vec![7usize], |job| *job + 1), vec![8]);
    }

    #[test]
    fn failures_are_returned_per_job_not_swallowed() {
        let jobs: Vec<usize> = (0..8).collect();
        let results: Vec<Result<usize, String>> = run_bounded(jobs, |job| {
            if *job % 2 == 0 {
                Ok(*job)
            } else {
                Err(format!("boom {job}"))
            }
        });
        assert_eq!(results.len(), 8);
        assert_eq!(results[0], Ok(0));
        assert_eq!(results[1], Err("boom 1".to_string()));
        assert_eq!(results[7], Err("boom 7".to_string()));
    }
}
