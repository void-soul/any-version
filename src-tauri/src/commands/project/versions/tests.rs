use super::collect_msix_files;
use super::filter_deps_for_arch;
use super::parse_channel_manifest_version;

/// 与真实 channel-rust-stable.toml 结构一致的样例（含提交信息后缀与嵌套 target 段）
const SAMPLE: &str = "manifest-version = \"2\"\ndate = \"2026-09-03\"\n\n\
        [pkg.cargo]\nversion = \"0.99.0 (797e8a9bc 2026-08-05)\"\n\n\
        [pkg.rust]\nversion = \"1.98.1 (48a229cea 2026-09-01)\"\n\
        git_commit_hash = \"48a229ceaefd4985c50990b14116b6d856af0985\"\n\n\
        [pkg.rust.target.x86_64-pc-windows-msvc]\navailable = true\n";

#[test]
fn test_parse_channel_manifest_version_with_commit_suffix() {
    assert_eq!(
        parse_channel_manifest_version(SAMPLE).as_deref(),
        Some("1.98.1")
    );
}

#[test]
fn test_parse_channel_manifest_version_plain_value() {
    let text = "[pkg.rust]\nversion = \"1.91.0\"\n";
    assert_eq!(
        parse_channel_manifest_version(text).as_deref(),
        Some("1.91.0")
    );
}

#[test]
fn test_parse_channel_manifest_version_missing_section() {
    assert_eq!(
        parse_channel_manifest_version("[pkg.cargo]\nversion = \"0.99.0\"\n"),
        None
    );
}

/// 依赖包归档里混着各架构的 .appx/.msix，只挑包文件，且要递归进子目录。
#[test]
fn test_collect_msix_files_recurses_and_filters() {
    let root = std::env::temp_dir().join(format!("msix-collect-{}", std::process::id()));
    let nested = root.join("x64").join("release");
    std::fs::create_dir_all(&nested).unwrap();
    std::fs::write(root.join("keep.txt"), b"x").unwrap();
    for name in ["dep.appx", "dep.msix", "dep.msixbundle"] {
        std::fs::write(root.join(name), b"x").unwrap();
    }
    std::fs::write(nested.join("deep.appxbundle"), b"x").unwrap();

    let mut found = Vec::new();
    collect_msix_files(&root, &mut found);
    let mut names: Vec<String> = found
        .iter()
        .map(|p| {
            std::path::Path::new(p)
                .file_name()
                .unwrap()
                .to_string_lossy()
                .to_string()
        })
        .collect();
    names.sort();
    assert_eq!(
        names,
        vec!["deep.appxbundle", "dep.appx", "dep.msix", "dep.msixbundle"]
    );

    let _ = std::fs::remove_dir_all(&root);
}

/// 依赖归档里三套架构混在一起，只留下与本机匹配的那套（x64 机器筛掉 arm64 / x86）。
#[test]
fn test_filter_deps_for_arch_keeps_matching_arch_only() {
    let deps = vec![
        "C:/t/Microsoft.VCLibs.140.00.UWPDesktop_14.0.30704.0_x64__8wekyb3d8bbwe.appx".to_string(),
        "C:/t/Microsoft.VCLibs.140.00.UWPDesktop_14.0.30704.0_x86__8wekyb3d8bbwe.appx".to_string(),
        "C:/t/Microsoft.VCLibs.140.00.UWPDesktop_14.0.30704.0_arm64__8wekyb3d8bbwe.appx"
            .to_string(),
        "C:/t/Microsoft.UI.Xaml.2.8_8.2310.30001.0_x64__8wekyb3d8bbwe.appx".to_string(),
    ];
    let kept = filter_deps_for_arch(deps, "x64");
    assert_eq!(kept.len(), 2, "只应保留两个 x64 包: {:?}", kept);
    assert!(kept.iter().all(|p| p.contains("_x64__")));
    assert!(!kept
        .iter()
        .any(|p| p.contains("_arm64__") || p.contains("_x86__")));
}

/// WinGet 依赖归档的真实布局（实测 v1.29.380）：**架构在目录名里、文件名只有
/// `_<arch>.appx`**，没有 Store 那套 `_x64__8wekyb3d8bbwe` 后缀。
/// 上一版按 `_x64__` 精确匹配 → 0 命中 → 兜底全量返回 → ARM64 被装 → 0x80073D10。
#[test]
fn test_filter_deps_matches_winget_dependency_zip_layout() {
    let deps = vec![
            "D:/any-versions/.tmp/winget_1/deps/robe/arm64/Microsoft.VCLibs.140.00.UWPDesktop_14.0.33728.0_arm64.appx".to_string(),
            "D:/any-versions/.tmp/winget_1/deps/robe/arm64/Microsoft.WindowsAppRuntime.1.8_8000.616.304.0_arm64.appx".to_string(),
            "D:/any-versions/.tmp/winget_1/deps/robe/x64/Microsoft.VCLibs.140.00.UWPDesktop_14.0.33728.0_x64.appx".to_string(),
            "D:/any-versions/.tmp/winget_1/deps/robe/x64/Microsoft.WindowsAppRuntime.1.8_8000.616.304.0_x64.appx".to_string(),
            "D:/any-versions/.tmp/winget_1/deps/robe/x86/Microsoft.VCLibs.140.00.UWPDesktop_14.0.33728.0_x86.appx".to_string(),
            "D:/any-versions/.tmp/winget_1/deps/robe/x86/Microsoft.WindowsAppRuntime.1.8_8000.616.304.0_x86.appx".to_string(),
        ];
    let kept = filter_deps_for_arch(deps, "x64");
    assert_eq!(kept.len(), 2, "x64 机器只该留下 x64 那两个: {:?}", kept);
    assert!(kept.iter().all(|p| p.contains("/x64/")));

    // x86 机器换 x86 那套；arm64 机器换 arm64 那套（且不能因为文件名里含 "arm" 被误判）
    let kept_x86 = filter_deps_for_arch(kept.clone(), "x86");
    assert!(kept_x86.is_empty(), "x64 包不能留给 x86 机器");
    let arm_deps = filter_deps_for_arch(deps_of_all_archs(), "arm64");
    assert_eq!(
        arm_deps.len(),
        2,
        "arm64 机器该留下 arm64 那两个: {:?}",
        arm_deps
    );
    assert!(arm_deps.iter().all(|p| p.contains("/arm64/")));
}

/// 架构无关的包（名字/目录里都没有架构段）必须保留 —— 排除规则只针对异架构。
#[test]
fn test_filter_deps_keeps_arch_neutral_packages() {
    let deps = vec![
        "C:/t/Microsoft.UI.Xaml.2.8_8.2310.30001.0_neutral__8wekyb3d8bbwe.appx".to_string(),
        "C:/t/deps/Microsoft.WindowsAppRuntime.1.8.appx".to_string(),
    ];
    assert_eq!(filter_deps_for_arch(deps, "x64").len(), 2);
}

fn deps_of_all_archs() -> Vec<String> {
    vec![
        "C:/t/deps/robe/arm64/Microsoft.VCLibs_14.0_arm64.appx".to_string(),
        "C:/t/deps/robe/arm64/Microsoft.WindowsAppRuntime.1.8_arm64.appx".to_string(),
        "C:/t/deps/robe/x64/Microsoft.VCLibs_14.0_x64.appx".to_string(),
        "C:/t/deps/robe/x64/Microsoft.WindowsAppRuntime.1.8_x64.appx".to_string(),
        "C:/t/deps/robe/x86/Microsoft.VCLibs_14.0_x86.appx".to_string(),
        "C:/t/deps/robe/x86/Microsoft.WindowsAppRuntime.1.8_x86.appx".to_string(),
    ]
}

#[test]
fn test_collect_msix_files_on_missing_dir_is_noop() {
    let mut found = Vec::new();
    collect_msix_files(std::path::Path::new("C:/definitely/not/here"), &mut found);
    assert!(found.is_empty());
}

/// 从 release 的 assets 里挑出唯一匹配的那一个（真实数据取自 Ghidra 12.1.4）。
#[test]
fn pick_asset_finds_the_one_zip_among_other_platform_archives() {
    let assets = vec![
        serde_json::json!({ "name": "ghidra_12.1.4_PUBLIC_20260921.zip",
                "browser_download_url": "https://example.com/ghidra_12.1.4_PUBLIC_20260921.zip" }),
        serde_json::json!({ "name": "ghidra_12.1.4_PUBLIC_20260921.tar.gz",
                "browser_download_url": "https://example.com/x.tar.gz" }),
        serde_json::json!({ "name": "ghidra_12.1.4_PUBLIC_20260921.7z",
                "browser_download_url": "https://example.com/x.7z" }),
    ];
    let (name, url) =
        super::pick_asset(&assets, "ghidra_12.1.4_PUBLIC_", ".zip").expect("应能挑出唯一的 zip");
    assert_eq!(name, "ghidra_12.1.4_PUBLIC_20260921.zip");
    assert!(url.ends_with("ghidra_12.1.4_PUBLIC_20260921.zip"));
}

/// **挑不出来必须报错，不能默默取第一个** —— 猜错比留空更糟：
/// 用户会下载到一个不对的东西，且完全看不出哪里错了。
#[test]
fn pick_asset_errors_when_nothing_matches() {
    let assets = vec![serde_json::json!({ "name": "ghidra_12.1.4_PUBLIC_20260921.tar.gz" })];
    let err =
        super::pick_asset(&assets, "ghidra_12.1.4_PUBLIC_", ".zip").expect_err("没有 zip 应报错");
    assert!(err.contains("没有匹配"), "实际: {}", err);
}

/// 多个匹配说明筛选条件不够窄，应把候选列出来而不是随便挑一个。
#[test]
fn pick_asset_errors_and_lists_candidates_when_ambiguous() {
    let assets = vec![
        serde_json::json!({ "name": "ghidra_12.1.4_PUBLIC_20260921.zip",
                "browser_download_url": "https://example.com/a.zip" }),
        serde_json::json!({ "name": "ghidra_12.1.4_PUBLIC_20260922.zip",
                "browser_download_url": "https://example.com/b.zip" }),
    ];
    let err =
        super::pick_asset(&assets, "ghidra_12.1.4_PUBLIC_", ".zip").expect_err("两个 zip 应报错");
    assert!(
        err.contains("20260921.zip") && err.contains("20260922.zip"),
        "应列出全部候选，实际: {}",
        err
    );
}

/// tag 与资产名的清洗规则（Ghidra 专用形态）。
#[test]
fn ghidra_tag_and_asset_prefix_are_derived_from_the_bare_version() {
    let v = "12.1.4";
    // 版本列表侧：tag_name `Ghidra_12.1.4_build` -> `12.1.4`
    let shown = super::apply_transform(
        "Ghidra_12.1.4_build",
        "trim_prefix:Ghidra_;trim_suffix:_build",
    );
    assert_eq!(shown, v);
    // asset 侧：tag 与资产名前缀都由同一个清洗后的版本号拼出
    assert_eq!(format!("Ghidra_{}_build", v), "Ghidra_12.1.4_build");
    assert_eq!(format!("ghidra_{}_PUBLIC_", v), "ghidra_12.1.4_PUBLIC_");
}

/// 断点续传的请求头：本地有数据才带 Range。
#[test]
fn range_header_only_present_when_local_data_exists() {
    assert_eq!(super::archives::range_header(0), None);
    assert_eq!(
        super::archives::range_header(5_714_149).as_deref(),
        Some("bytes=5714149-")
    );
}

/// 续传时总长度要加上断点，否则进度条永远显示很小。
#[test]
fn total_length_adds_resume_offset() {
    assert_eq!(super::archives::total_length(Some(100), 0), 100);
    assert_eq!(super::archives::total_length(Some(100), 900), 1000);
    assert_eq!(super::archives::total_length(None, 900), 0);
}

/// 临时目录名里的非法字符要换成下划线（Windows 文件名限制）。
#[test]
fn dir_component_sanitizer_replaces_unsafe_chars() {
    assert_eq!(super::archives::sanitize_dir_component("v3.4.3"), "v3.4.3");
    assert_eq!(
        super::archives::sanitize_dir_component("26.0.2+10"),
        "26.0.2+10"
    );
    assert_eq!(
        super::archives::sanitize_dir_component("a/b\\c:d"),
        "a_b_c_d"
    );
    assert_eq!(super::archives::sanitize_dir_component(""), "unnamed");
    assert_eq!(super::archives::sanitize_dir_component(".."), "unnamed");
}

/// 陈旧判定规则：超过阈值才算陈旧。
#[test]
fn stale_rule_uses_age_threshold() {
    let now = 1_800_000_000u64;
    let day = 24 * 3600;
    assert!(super::archives::is_stale(now - 8 * day, now, 7 * day));
    assert!(!super::archives::is_stale(now - 1 * day, now, 7 * day));
    assert!(!super::archives::is_stale(now, now, 7 * day));
}

/// 别的模块的目录（名字里没有下划线）不能被清理；新的半截包也要留着。
#[test]
fn cleanup_keeps_foreign_and_fresh_temp_dirs() {
    let root = std::env::temp_dir().join(format!("kira-tmp-cleanup-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("create temp root");

    let fresh = root.join("sdk_v3.4.3");
    let foreign = root.join("ocr-assets");
    for dir in [&fresh, &foreign] {
        std::fs::create_dir_all(dir).expect("create dir");
    }

    super::archives::cleanup_stale_temp_dirs(&root);

    assert!(fresh.exists(), "新目录要保留（半截包还要用来续传）");
    assert!(foreign.exists(), "别的模块的目录不能误删");
    let _ = std::fs::remove_dir_all(&root);
}

/// 下载失败时保留半截包（下次断点续传），成功时才清理临时目录。
#[test]
fn temp_dir_guard_keeps_partial_only_when_asked() {
    let root = std::env::temp_dir().join(format!("kira-tmp-guard-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);

    let keep_dir = root.join("keep");
    std::fs::create_dir_all(&keep_dir).expect("create keep dir");
    {
        let mut guard = super::TempDirGuard::new(keep_dir.clone());
        guard.keep_partial();
    }
    assert!(keep_dir.exists(), "标了保留就不该删");

    let drop_dir = root.join("drop");
    std::fs::create_dir_all(&drop_dir).expect("create drop dir");
    {
        let _guard = super::TempDirGuard::new(drop_dir.clone());
    }
    assert!(!drop_dir.exists(), "默认要清理");
    let _ = std::fs::remove_dir_all(&root);
}

/// 半截包必须属于同一个 URL 才能续传（否则宁可直接重下）。
#[test]
fn resume_requires_matching_url_marker() {
    let root = std::env::temp_dir().join(format!("kira-resume-marker-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("create root");
    let dest = root.join("archive.tar.gz");
    std::fs::write(&dest, b"partial").expect("write partial");

    // 没有来源标记：来源不明，不续传。
    assert!(!super::archives::can_resume(
        &dest,
        "https://example.test/a.tar.gz"
    ));
    // 标记一致：可以续传。
    std::fs::write(
        super::archives::resume_marker_path(&dest),
        "https://example.test/a.tar.gz",
    )
    .expect("write marker");
    assert!(super::archives::can_resume(
        &dest,
        "https://example.test/a.tar.gz"
    ));
    // 标记不一致（同一个版本换了下载地址）：不能续传。
    assert!(!super::archives::can_resume(
        &dest,
        "https://example.test/b.tar.gz"
    ));

    let _ = std::fs::remove_dir_all(&root);
}
