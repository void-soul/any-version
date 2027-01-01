//! WorkBuddy 5.12+ 的「启动器 / Electron 拆分」解析（对齐参考 cockpit-tools `bd4e54de`）。
//!
//! 真机实测（2026-12-05，本机 5.12.3）：顶层 `WorkBuddy.exe` 只是**启动器**，
//! 以 `ELECTRON_RUN_AS_NODE=1 -e <js>` 运行它拿不到 `loggerGet` 的 JSON（输出格式无效）；
//! 真正的 Electron 在 `versions/<ver>/WorkBuddy-app.exe`，用它才返回
//! `{version, atRestSecretKey, atRestDeveloperPublicKey}`。
//!
//! 我们此前只按「启动器路径」取密钥 ⇒ 5.12+ 的机器上 2API 整个起不来
//! （预检第一项就失败，且错误信息只说「输出格式无效」，很难联想到目录结构变了）。

use std::path::{Path, PathBuf};

/// 把「启动器路径 / 安装目录」解析成真正能当 node 跑的 Electron 可执行文件。
///
/// 规则（与参考一致）：
/// - 传目录 → 先当它是安装根，取 `WorkBuddy.exe` 当启动器；
/// - 启动器同级的 `versions/<数字版本>/WorkBuddy-app.exe` 里取**版本号最大**的一个；
/// - 没有 `versions` 目录 / 没有可解析的版本 / 版本目录里没有 `WorkBuddy-app.exe` → 回落启动器
///   （5.11 及更早就是这种形态，行为不变）。
#[cfg(any(windows, test))]
pub(super) fn official_node_executable(path: &Path) -> PathBuf {
    let launcher = if path.is_dir() {
        path.join("WorkBuddy.exe")
    } else {
        path.to_path_buf()
    };
    let Some(parent) = launcher
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    else {
        return launcher;
    };
    let Ok(entries) = std::fs::read_dir(parent.join("versions")) else {
        return launcher;
    };
    entries
        .flatten()
        .filter_map(|entry| {
            if !entry.file_type().ok()?.is_dir() {
                return None;
            }
            // 版本目录名必须是纯数字段（`.5.12.3.stub` 这类占位目录解析失败即跳过）。
            let version = entry
                .file_name()
                .to_str()?
                .split('.')
                .map(str::parse::<u32>)
                .collect::<Result<Vec<_>, _>>()
                .ok()?;
            let executable = entry.path().join("WorkBuddy-app.exe");
            executable.is_file().then_some((version, executable))
        })
        .max_by(|(left, _), (right, _)| left.cmp(right))
        .map(|(_, executable)| executable)
        .unwrap_or(launcher)
}

/// 非 Windows 没有启动器拆分这回事：原样返回（保持 macOS/Linux 的既有行为）。
#[cfg(not(any(windows, test)))]
pub(super) fn official_node_executable(path: &Path) -> PathBuf {
    path.to_path_buf()
}

/// 候选列表整体解析并去重（保持原顺序）。
pub(super) fn resolve_all(candidates: &[PathBuf]) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for candidate in candidates {
        let executable = official_node_executable(candidate);
        if !out.contains(&executable) {
            out.push(executable);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("kira-official-exe-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn touch(path: &Path) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"").unwrap();
    }

    #[test]
    fn launcher_without_versions_dir_is_unchanged() {
        let root = temp_root("plain");
        let launcher = root.join("WorkBuddy.exe");
        touch(&launcher);
        assert_eq!(official_node_executable(&launcher), launcher);
        // 传安装目录等价于传启动器
        assert_eq!(official_node_executable(&root), launcher);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn picks_the_highest_versioned_electron_executable() {
        let root = temp_root("versions");
        let launcher = root.join("WorkBuddy.exe");
        touch(&launcher);
        for version in ["5.12.1", "5.12.3", "5.9.10"] {
            touch(
                &root
                    .join("versions")
                    .join(version)
                    .join("WorkBuddy-app.exe"),
            );
        }
        // 占位目录与缺可执行文件的版本目录都要被跳过
        std::fs::create_dir_all(root.join("versions/.5.12.3.stub")).unwrap();
        std::fs::create_dir_all(root.join("versions/5.13.0")).unwrap();
        assert_eq!(
            official_node_executable(&launcher),
            root.join("versions/5.12.3/WorkBuddy-app.exe"),
            "应取数字版本最大的那个（5.13.0 没有 WorkBuddy-app.exe，不算）"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn resolve_all_dedupes_and_keeps_order() {
        let root = temp_root("dedupe");
        let launcher = root.join("WorkBuddy.exe");
        touch(&launcher);
        touch(&root.join("versions/5.12.3/WorkBuddy-app.exe"));
        let resolved = resolve_all(&[launcher.clone(), root.clone(), launcher.clone()]);
        assert_eq!(
            resolved,
            vec![root.join("versions/5.12.3/WorkBuddy-app.exe")],
            "启动器与安装目录解析到同一个 Electron，只留一份"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
