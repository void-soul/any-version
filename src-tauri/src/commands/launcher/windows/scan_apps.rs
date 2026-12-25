use super::*;

fn lnk_stem(path: &str) -> String {
    Path::new(path)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default()
}

fn fill_lnk_icon(info: &mut ShortcutInfo, lnk_path: &str) {
    let custom = info
        .icon_path
        .as_deref()
        .and_then(extract_shortcut_custom_icon);
    info.icon_base64 = custom.or_else(|| {
        if !info.target_path.is_empty() && Path::new(&info.target_path).exists() {
            extract_file_icon(&info.target_path).or_else(|| extract_file_icon(lnk_path))
        } else {
            extract_file_icon(lnk_path)
        }
    });
}

/// 把单个 JSON 或数组 JSON 解析成按 `Idx` 对齐的 ShortcutInfo 列表（纯函数，不取图标）。
pub(super) fn parse_batch_shortcut_items(
    paths: &[String],
    text: &str,
) -> Vec<Option<ShortcutInfo>> {
    let mut out = vec![None; paths.len()];
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return out;
    }
    let arr: Vec<serde_json::Value> =
        if let Ok(list) = serde_json::from_str::<Vec<serde_json::Value>>(trimmed) {
            list
        } else if let Ok(one) = serde_json::from_str::<serde_json::Value>(trimmed) {
            if one.is_object() {
                vec![one]
            } else {
                return out;
            }
        } else {
            return out;
        };

    for item in arr {
        let Some(idx) = item["Idx"].as_u64().map(|v| v as usize) else {
            continue;
        };
        if idx >= paths.len() || out[idx].is_some() {
            continue;
        }
        let lnk = &paths[idx];
        let mut target_path = item["Target"].as_str().unwrap_or("").to_string();
        if target_path.is_empty() {
            target_path = lnk.clone();
        }
        let target_obj = Path::new(&target_path);
        let is_dir = target_obj.is_dir();
        let mut working_dir = item["WorkDir"].as_str().unwrap_or("").to_string();
        if working_dir.is_empty() {
            if is_dir {
                working_dir = target_path.clone();
            } else if let Some(parent) = target_obj.parent() {
                working_dir = parent.to_string_lossy().to_string();
            }
        }
        let icon_loc = item["IconLoc"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string());
        out[idx] = Some(ShortcutInfo {
            name: lnk_stem(lnk),
            target_path,
            arguments: item["Args"].as_str().unwrap_or("").to_string(),
            working_dir,
            icon_path: icon_loc,
            is_dir,
            icon_base64: None,
        });
    }
    out
}

static BATCH_LNK_SEQ: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1);

/// 一次 PowerShell 进程批量解析所有 .lnk，替代逐个 spawn（293 个约 4.5 分钟 -> 数秒）。
pub(super) fn resolve_shortcuts_batch(paths: &[String]) -> Vec<ShortcutInfo> {
    if paths.is_empty() {
        return Vec::new();
    }
    let seq = BATCH_LNK_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp_path = std::env::temp_dir().join(format!(
        "kira_lnk_batch_{}_{}.json",
        std::process::id(),
        seq
    ));
    let written = serde_json::to_vec(paths)
        .ok()
        .and_then(|bytes| std::fs::write(&tmp_path, bytes).ok());

    let mut parsed: Vec<Option<ShortcutInfo>> = vec![None; paths.len()];
    if written.is_some() {
        let quoted = tmp_path.to_string_lossy().replace('\'', "''");
        let script = format!(
            r#"
[Console]::OutputEncoding=[System.Text.Encoding]::UTF8;
$OutputEncoding=[System.Text.Encoding]::UTF8;
$sh = New-Object -ComObject WScript.Shell
$paths = [string[]](Get-Content -LiteralPath '{}' -Raw -Encoding UTF8 | ConvertFrom-Json)
$out = New-Object System.Collections.ArrayList
for ($i = 0; $i -lt $paths.Count; $i++) {{
    try {{
        $sc = $sh.CreateShortcut([string]$paths[$i])
        [void]$out.Add([PSCustomObject]@{{
            Idx = $i
            Target = $sc.TargetPath
            Args = $sc.Arguments
            WorkDir = $sc.WorkingDirectory
            IconLoc = $sc.IconLocation
        }})
    }} catch {{}}
}}
if ($out.Count -gt 0) {{ ConvertTo-Json -InputObject $out.ToArray() -Compress }}
"#,
            quoted
        );
        let output = std::process::Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .creation_flags_hidden()
            .output();
        if let Ok(out) = output {
            if out.status.success() {
                let text = crate::commands::cache::decode_cp_output(&out.stdout);
                parsed = parse_batch_shortcut_items(paths, &text);
            }
        }
    }
    let _ = std::fs::remove_file(&tmp_path);

    paths
        .iter()
        .enumerate()
        .map(|(i, lnk)| {
            if let Some(mut info) = parsed[i].take() {
                fill_lnk_icon(&mut info, lnk);
                return info;
            }
            resolve_shortcut(lnk).unwrap_or_else(|| ShortcutInfo {
                name: lnk_stem(lnk),
                target_path: lnk.clone(),
                arguments: String::new(),
                working_dir: String::new(),
                icon_path: None,
                is_dir: false,
                icon_base64: extract_file_icon(lnk),
            })
        })
        .collect()
}

/// 扫描 Windows 开始菜单（公共与当前用户）
pub fn scan_start_menu() -> Vec<ScannedProgram> {
    let mut results = Vec::new();
    let mut seen_paths = HashSet::new();
    let mut lnk_entries: Vec<(String, Option<String>)> = Vec::new();

    let mut search_dirs = Vec::new();
    if let Ok(appdata) = std::env::var("APPDATA") {
        search_dirs.push(PathBuf::from(appdata).join(r"Microsoft\Windows\Start Menu\Programs"));
    }
    if let Ok(programdata) = std::env::var("PROGRAMDATA") {
        search_dirs.push(PathBuf::from(programdata).join(r"Microsoft\Windows\Start Menu\Programs"));
    }

    for dir in search_dirs {
        if !dir.exists() {
            continue;
        }
        for entry in walkdir::WalkDir::new(&dir)
            .into_iter()
            .filter_map(|e| e.ok())
        {
            let path = entry.path();
            if path.is_file()
                && path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.eq_ignore_ascii_case("lnk"))
                    .unwrap_or(false)
            {
                let path_str = path.to_string_lossy().to_string();
                if seen_paths.insert(path_str.to_lowercase()) {
                    let cat = path
                        .parent()
                        .and_then(|p| p.file_name())
                        .and_then(|n| n.to_str())
                        .map(|s| s.to_string());
                    lnk_entries.push((path_str, cat));
                }
            }
        }
    }

    let paths: Vec<String> = lnk_entries.iter().map(|(p, _)| p.clone()).collect();
    let infos = resolve_shortcuts_batch(&paths);
    for ((_, category), info) in lnk_entries.into_iter().zip(infos.into_iter()) {
        let target_lower = info.target_path.to_lowercase();
        if target_lower.contains("uninstall") || target_lower.contains("卸载") {
            continue;
        }
        results.push(ScannedProgram {
            name: info.name,
            target: info.target_path,
            params: if info.arguments.is_empty() {
                None
            } else {
                Some(info.arguments)
            },
            icon: info.icon_base64,
            category,
            is_dir: info.is_dir,
        });
    }
    results.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    results
}

pub(super) fn collect_desktop_candidates(dirs: &[(PathBuf, String)]) -> Vec<(PathBuf, String)> {
    let mut items = Vec::new();
    for (dir, source) in dirs {
        let Ok(rd) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in rd.filter_map(|e| e.ok()) {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let ext_ok = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("lnk") || e.eq_ignore_ascii_case("exe"))
                .unwrap_or(false);
            if ext_ok {
                items.push((path, source.clone()));
            }
        }
    }
    items.sort_by(|a, b| {
        let an =
            a.0.file_name()
                .map(|s| s.to_string_lossy().to_lowercase())
                .unwrap_or_default();
        let bn =
            b.0.file_name()
                .map(|s| s.to_string_lossy().to_lowercase())
                .unwrap_or_default();
        an.cmp(&bn)
    });
    items
}

pub(super) fn merge_desktop_programs(entries: Vec<ScannedProgram>) -> Vec<ScannedProgram> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for p in entries {
        let key = (
            p.target.to_lowercase(),
            p.params.clone().unwrap_or_default(),
        );
        if seen.insert(key) {
            out.push(p);
        }
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

fn desktop_known_folder(csidl: i32, fallback: Option<PathBuf>) -> Option<PathBuf> {
    let mut buf = [0u16; MAX_PATH as usize];
    let hr = unsafe {
        SHGetFolderPathW(
            std::ptr::null_mut(),
            csidl,
            std::ptr::null_mut(),
            SHGFP_TYPE_CURRENT as u32,
            buf.as_mut_ptr(),
        )
    };
    if hr == 0 {
        if let Some(end) = buf.iter().position(|&c| c == 0) {
            let s = String::from_utf16_lossy(&buf[..end]);
            if !s.trim().is_empty() {
                return Some(PathBuf::from(s));
            }
        }
    }
    fallback
}

/// 扫描个人桌面（含重定向目录）与公共桌面（含 All Users Desktop）的快捷方式和 exe。
/// 避免 Windows 文件选择框左侧「桌面」只进个人目录导致公共桌面图标选不到。
pub fn scan_desktop() -> Vec<ScannedProgram> {
    let personal = desktop_known_folder(
        CSIDL_DESKTOPDIRECTORY as i32,
        std::env::var_os("USERPROFILE")
            .map(PathBuf::from)
            .map(|p| p.join("Desktop")),
    );
    let public = desktop_known_folder(
        CSIDL_COMMON_DESKTOPDIRECTORY as i32,
        std::env::var_os("PUBLIC")
            .map(PathBuf::from)
            .map(|p| p.join("Desktop")),
    );
    let mut dirs: Vec<(PathBuf, String)> = Vec::new();
    let mut seen_dirs = HashSet::new();
    for (dir, label) in [(personal, "personal"), (public, "public")] {
        if let Some(d) = dir {
            if seen_dirs.insert(d.to_string_lossy().to_lowercase()) {
                dirs.push((d, label.to_string()));
            }
        }
    }

    let candidates = collect_desktop_candidates(&dirs);
    let lnk_paths: Vec<String> = candidates
        .iter()
        .map(|(p, _)| p.to_string_lossy().to_string())
        .filter(|s| s.to_lowercase().ends_with(".lnk"))
        .collect();
    let mut lnk_infos = resolve_shortcuts_batch(&lnk_paths).into_iter();
    let mut out = Vec::new();
    for (path, source) in candidates {
        let pstr = path.to_string_lossy().to_string();
        let info = if pstr.to_lowercase().ends_with(".lnk") {
            lnk_infos.next()
        } else {
            resolve_shortcut(&pstr)
        };
        if let Some(info) = info {
            out.push(ScannedProgram {
                name: info.name,
                target: info.target_path,
                params: if info.arguments.is_empty() {
                    None
                } else {
                    Some(info.arguments)
                },
                icon: info.icon_base64,
                category: Some(source),
                is_dir: info.is_dir,
            });
        }
    }
    merge_desktop_programs(out)
}
