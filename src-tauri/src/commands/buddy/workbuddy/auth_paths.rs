//! WorkBuddy 登录文件路径解析（对齐客户端 5.13+ 的 auth 存储迁移）。
//!
//! 5.13.1 起 daemon 登录文件从 legacy 目录
//! （`<CodeBuddyExtension>/Data/Public/auth/workbuddy-desktop.info`）
//! 迁到 `<共享数据目录>/auth/<authentication.id>.info`，迁移**只做一次**，
//! 之后客户端**只读新路径**，legacy 永不回读。真机（2026-12-14）实测：
//! `~/.workbuddy/auth/workbuddy-desktop.info` + 同目录 `.migrated` 标记。
//!
//! 判定与客户端 `resolveSettledState` / `resolveAuthFileForSyncRead` 同构：
//! 新文件存在 **或** `<新>.logged-out` 存在 **或** `<新>.migrated` 存在 → 用新路径；
//! 三者皆无 → 客户端尚未迁移，仍用 legacy（由客户端自己迁移）。
//!
//! 我们**不写** `.migrated`：那是客户端自己的迁移记录。
//!
//! 平台范围：只有 Windows 有真机证据，其余平台保持 legacy 现状。

use std::path::{Path, PathBuf};

use super::super::models::BuddyPlatform;

/// 登出标记后缀：标记在时客户端**完全不读**登录文件。
const LOGOUT_MARKER_SUFFIX: &str = ".logged-out";
/// 客户端一次性迁移标记后缀：存在即表示「已迁移，legacy 不再回读」。
const MIGRATED_MARKER_SUFFIX: &str = ".migrated";

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut raw = path.as_os_str().to_os_string();
    raw.push(suffix);
    PathBuf::from(raw)
}

/// 客户端是否已在这条路径上落定（文件 / 登出标记 / 迁移标记任一存在）。
fn has_state(path: &Path) -> bool {
    path.exists()
        || with_suffix(path, LOGOUT_MARKER_SUFFIX).exists()
        || with_suffix(path, MIGRATED_MARKER_SUFFIX).exists()
}

/// legacy 登录文件（5.13 之前的唯一位置，迁移后仅作迁移源）。
pub(crate) fn legacy_auth_file_path(platform: BuddyPlatform) -> Option<PathBuf> {
    let file_name = platform.auth_file_name();
    if file_name.is_empty() {
        return None;
    }
    let home = dirs::home_dir()?;
    #[cfg(target_os = "windows")]
    {
        return Some(
            home.join("AppData")
                .join("Local")
                .join("CodeBuddyExtension")
                .join("Data")
                .join("Public")
                .join("auth")
                .join(file_name),
        );
    }
    #[cfg(target_os = "macos")]
    {
        return Some(
            home.join("Library")
                .join("Application Support")
                .join("CodeBuddyExtension")
                .join("Data")
                .join("Public")
                .join("auth")
                .join(file_name),
        );
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        return Some(
            home.join(".local")
                .join("share")
                .join("CodeBuddyExtension")
                .join("Data")
                .join("Public")
                .join("auth")
                .join(file_name),
        );
    }
    #[allow(unreachable_code)]
    None
}

/// 客户端 5.13+ 的 daemon auth 目录：`<WORKBUDDY_CONFIG_DIR 或 ~/.workbuddy>/auth`。
///
/// 非 Windows 没有真机证据，一律返回 `None`（= 保持 legacy 现状）。
#[cfg(target_os = "windows")]
fn daemon_auth_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("WORKBUDDY_CONFIG_DIR") {
        let trimmed = dir.to_string_lossy().trim().to_string();
        if !trimmed.is_empty() {
            return Some(PathBuf::from(trimmed).join("auth"));
        }
    }
    Some(dirs::home_dir()?.join(".workbuddy").join("auth"))
}

#[cfg(not(target_os = "windows"))]
fn daemon_auth_dir() -> Option<PathBuf> {
    None
}

/// 期望文件名没落定时，按目录里实际存在的状态位反查客户端用的 `<id>.info`。
///
/// 客户端的 `authentication.id` 可配置（真机是 `workbuddy-desktop`），所以不能只认一个名字；
/// 但**歧义时不猜**（多个候选 → 回退 legacy），避免认错登录文件。
fn discover_by_state(dir: &Path) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    let mut candidates: Vec<PathBuf> = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let base = name
            .strip_suffix(MIGRATED_MARKER_SUFFIX)
            .or_else(|| name.strip_suffix(LOGOUT_MARKER_SUFFIX))
            .unwrap_or(&name);
        if !base.ends_with(".info") {
            continue;
        }
        let candidate = dir.join(base);
        if has_state(&candidate) && !candidates.contains(&candidate) {
            candidates.push(candidate);
        }
    }
    if candidates.len() == 1 {
        candidates.pop()
    } else {
        None
    }
}

fn resolve_effective(
    legacy: Option<PathBuf>,
    daemon_dir: Option<PathBuf>,
    file_name: &str,
) -> Option<PathBuf> {
    if file_name.is_empty() {
        return legacy;
    }
    if let Some(dir) = daemon_dir {
        let expected = dir.join(file_name);
        if has_state(&expected) {
            return Some(expected);
        }
        if let Some(found) = discover_by_state(&dir) {
            return Some(found);
        }
    }
    legacy
}

/// 客户端当前实际读取的登录文件（切号写回、写后校验、登出标记判定都必须用它）。
pub(crate) fn effective_auth_file_path(platform: BuddyPlatform) -> Option<PathBuf> {
    resolve_effective(
        legacy_auth_file_path(platform),
        daemon_auth_dir(),
        platform.auth_file_name(),
    )
}

fn pick_from_dir(dir: &Path) -> Option<PathBuf> {
    let current = dir.join("workbuddy-desktop.info");
    if current.is_file() {
        return Some(current);
    }
    let entries = std::fs::read_dir(dir).ok()?;
    entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().map(|x| x == "info").unwrap_or(false))
        .filter(|p| p.is_file())
        .max_by_key(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok())
}

/// daemon 目录是否已落定（客户端已迁移）。
fn daemon_dir_settled(dir: &Path, file_name: &str) -> bool {
    has_state(&dir.join(file_name)) || discover_by_state(dir).is_some()
}

/// 2API 定位登录态文件：显式目录优先，其次客户端生效路径。
///
/// 与面板共用同一份登录态：切号只写生效路径后，2API 若仍读 legacy 就会用旧账号发请求。
/// 客户端**已迁移**时 legacy 已死，即使新路径暂时没有文件也**不再回退**
/// （回退会拿到另一个账号的陈旧凭据）。
pub(crate) fn find_auth_file_with_override(override_dir: Option<PathBuf>) -> Option<PathBuf> {
    if let Some(dir) = override_dir {
        if let Some(found) = pick_from_dir(&dir) {
            return Some(found);
        }
    }
    let file_name = BuddyPlatform::Workbuddy.auth_file_name();
    if let Some(dir) = daemon_auth_dir() {
        if daemon_dir_settled(&dir, file_name) {
            return effective_auth_file_path(BuddyPlatform::Workbuddy).filter(|p| p.is_file());
        }
    }
    // 客户端尚未迁移：保持既有行为（当前文件 → 目录内 mtime 最新的 .info）
    let legacy = legacy_auth_file_path(BuddyPlatform::Workbuddy)?;
    if legacy.is_file() {
        return Some(legacy);
    }
    pick_from_dir(legacy.parent()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "kira-auth-paths-{}-{}-{}",
            tag,
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn daemon_file_wins_when_present() {
        let root = temp_dir("present");
        let daemon = root.join("daemon");
        let legacy = root.join("legacy").join("workbuddy-desktop.info");
        std::fs::create_dir_all(&daemon).unwrap();
        std::fs::create_dir_all(legacy.parent().unwrap()).unwrap();
        std::fs::write(&legacy, "{}").unwrap();
        std::fs::write(daemon.join("workbuddy-desktop.info"), "{}").unwrap();
        let resolved = resolve_effective(
            Some(legacy.clone()),
            Some(daemon.clone()),
            "workbuddy-desktop.info",
        );
        assert_eq!(resolved, Some(daemon.join("workbuddy-desktop.info")));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn migration_marker_alone_switches_to_daemon_path() {
        // 客户端判据：只要 `.migrated` 在，legacy 就永不回读 —— 文件还没落定也必须用新路径
        let root = temp_dir("marker");
        let daemon = root.join("daemon");
        let legacy = root.join("legacy").join("workbuddy-desktop.info");
        std::fs::create_dir_all(&daemon).unwrap();
        std::fs::create_dir_all(legacy.parent().unwrap()).unwrap();
        std::fs::write(&legacy, "{}").unwrap();
        std::fs::write(daemon.join("workbuddy-desktop.info.migrated"), "{}").unwrap();
        let resolved = resolve_effective(
            Some(legacy.clone()),
            Some(daemon.clone()),
            "workbuddy-desktop.info",
        );
        assert_eq!(resolved, Some(daemon.join("workbuddy-desktop.info")));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn logout_marker_alone_switches_to_daemon_path() {
        let root = temp_dir("loggedout");
        let daemon = root.join("daemon");
        let legacy = root.join("legacy").join("workbuddy-desktop.info");
        std::fs::create_dir_all(&daemon).unwrap();
        std::fs::create_dir_all(legacy.parent().unwrap()).unwrap();
        std::fs::write(&legacy, "{}").unwrap();
        std::fs::write(daemon.join("workbuddy-desktop.info.logged-out"), "x").unwrap();
        let resolved = resolve_effective(
            Some(legacy.clone()),
            Some(daemon.clone()),
            "workbuddy-desktop.info",
        );
        assert_eq!(resolved, Some(daemon.join("workbuddy-desktop.info")));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn unmigrated_client_keeps_legacy_path() {
        // 客户端尚未迁移：不能抢在它前面造出新文件，否则会改变它的迁移时序
        let root = temp_dir("unmigrated");
        let daemon = root.join("daemon");
        let legacy = root.join("legacy").join("workbuddy-desktop.info");
        std::fs::create_dir_all(&daemon).unwrap();
        std::fs::create_dir_all(legacy.parent().unwrap()).unwrap();
        std::fs::write(&legacy, "{}").unwrap();
        let resolved = resolve_effective(
            Some(legacy.clone()),
            Some(daemon.clone()),
            "workbuddy-desktop.info",
        );
        assert_eq!(resolved, Some(legacy));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn differently_named_id_is_discovered_when_unique() {
        // authentication.id 可配置：期望名没落定时按实际状态位反查
        let root = temp_dir("otherid");
        let daemon = root.join("daemon");
        let legacy = root.join("legacy").join("workbuddy-desktop.info");
        std::fs::create_dir_all(&daemon).unwrap();
        std::fs::create_dir_all(legacy.parent().unwrap()).unwrap();
        std::fs::write(&legacy, "{}").unwrap();
        std::fs::write(daemon.join("auth.info"), "{}").unwrap();
        let resolved = resolve_effective(
            Some(legacy.clone()),
            Some(daemon.clone()),
            "workbuddy-desktop.info",
        );
        assert_eq!(resolved, Some(daemon.join("auth.info")));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn ambiguous_candidates_fall_back_to_legacy() {
        // 多个候选 = 认不准，歧义时不猜（否则可能认错登录文件）
        let root = temp_dir("ambiguous");
        let daemon = root.join("daemon");
        let legacy = root.join("legacy").join("workbuddy-desktop.info");
        std::fs::create_dir_all(&daemon).unwrap();
        std::fs::create_dir_all(legacy.parent().unwrap()).unwrap();
        std::fs::write(&legacy, "{}").unwrap();
        std::fs::write(daemon.join("a.info"), "{}").unwrap();
        std::fs::write(daemon.join("b.info"), "{}").unwrap();
        let resolved = resolve_effective(
            Some(legacy.clone()),
            Some(daemon.clone()),
            "workbuddy-desktop.info",
        );
        assert_eq!(resolved, Some(legacy));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn non_workbuddy_platform_has_no_auth_file() {
        assert!(legacy_auth_file_path(BuddyPlatform::CodebuddyCn).is_none());
    }
}
