use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use super::scan_apps::{
    collect_desktop_candidates, merge_desktop_programs, parse_batch_shortcut_items,
    resolve_shortcuts_batch,
};
use crate::commands::launcher::models::ScannedProgram;

static TEST_SEQ: AtomicUsize = AtomicUsize::new(1);

struct TempDirGuard(PathBuf);

impl TempDirGuard {
    fn new(tag: &str) -> Self {
        let seq = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "kira_launcher_test_{}_{}_{}",
            tag,
            std::process::id(),
            seq
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn parse_batch_shortcut_items_maps_by_idx_and_handles_single_object() {
    let paths = vec![
        r"C:\Users\Public\Desktop\J-Flash V9.82.lnk".to_string(),
        r"C:\Users\Public\Desktop\J-Link Commander V9.82.lnk".to_string(),
        r"D:\nonexistent\Third.lnk".to_string(),
    ];
    let json = r#"[
        {"Idx":1,"Target":"D:\\Tools\\JLink.exe","Args":"-Commander","WorkDir":"D:\\Tools","IconLoc":",0"},
        {"Idx":0,"Target":"D:\\Tools\\JFlash.exe","Args":"","WorkDir":"","IconLoc":"C:\\icon.ico,0"},
        {"Idx":9,"Target":"D:\\Other.exe","Args":"","WorkDir":"","IconLoc":""}
    ]"#;
    let out = parse_batch_shortcut_items(&paths, json);
    assert_eq!(out.len(), 3);
    let second = out[0].as_ref().unwrap();
    assert_eq!(second.name, "J-Flash V9.82");
    assert_eq!(second.target_path, r"D:\Tools\JFlash.exe");
    assert_eq!(
        second.working_dir, r"D:\Tools",
        "empty WorkDir falls back to target parent dir"
    );
    assert_eq!(second.icon_path.as_deref(), Some("C:\\icon.ico,0"));
    assert!(
        second.icon_base64.is_none(),
        "pure parser must not extract icons"
    );

    let first = out[1].as_ref().unwrap();
    assert_eq!(first.name, "J-Link Commander V9.82");
    assert_eq!(first.arguments, "-Commander");
    assert_eq!(first.working_dir, r"D:\Tools");

    assert!(
        out[2].is_none(),
        "Idx out of range must not collide with missing item 2"
    );

    let single = parse_batch_shortcut_items(
        &paths[..1],
        r#"{"Idx":0,"Target":"D:\\One.exe","Args":"","WorkDir":"","IconLoc":""}"#,
    );
    assert_eq!(single.len(), 1);
    assert_eq!(single[0].as_ref().unwrap().target_path, r"D:\One.exe");
    assert_eq!(
        parse_batch_shortcut_items(&paths, "not json")
            .into_iter()
            .flatten()
            .count(),
        0
    );
    assert_eq!(parse_batch_shortcut_items(&[], "[]").len(), 0);
}

#[test]
fn collect_desktop_candidates_collects_lnk_and_exe_from_personal_and_public() {
    let personal = TempDirGuard::new("personal");
    let public = TempDirGuard::new("public");
    fs::write(personal.path().join("Kira.lnk"), b"dummy").unwrap();
    fs::write(public.path().join("J-Flash V9.82.lnk"), b"dummy").unwrap();
    fs::write(public.path().join("J-Link Commander V9.82.lnk"), b"dummy").unwrap();
    fs::write(public.path().join("OpenFilm.exe"), b"MZ").unwrap();
    fs::write(public.path().join("notes.txt"), b"skip").unwrap();
    fs::write(public.path().join(".hidden.lnk"), b"skip").unwrap();
    fs::create_dir_all(public.path().join("DirShortcut.lnk")).unwrap();

    let dirs = vec![
        (personal.path().to_path_buf(), "personal".to_string()),
        (public.path().to_path_buf(), "public".to_string()),
    ];
    let items = collect_desktop_candidates(&dirs);
    assert_eq!(
        items.len(),
        4,
        "only files with .lnk/.exe extension and non-dot names are collected"
    );
    let names: Vec<String> = items
        .iter()
        .map(|(p, _)| p.file_stem().unwrap().to_string_lossy().to_string())
        .collect();
    assert_eq!(
        names,
        vec![
            "J-Flash V9.82",
            "J-Link Commander V9.82",
            "Kira",
            "OpenFilm"
        ]
    );
    for (path, source) in &items {
        if path.to_string_lossy().contains("Kira") {
            assert_eq!(source, "personal");
        } else {
            assert_eq!(source, "public");
        }
    }
}

#[test]
fn merge_desktop_programs_dedupes_target_case_insensitively_and_sorts() {
    let mk = |name: &str, target: &str, params: Option<&str>| ScannedProgram {
        name: name.to_string(),
        target: target.to_string(),
        params: params.map(|s| s.to_string()),
        icon: None,
        category: Some("public".to_string()),
        is_dir: false,
    };
    let merged = merge_desktop_programs(vec![
        mk("zeta", r"D:\Apps\Z.exe", None),
        mk("Alpha Dup", r"D:\Apps\A.exe", None),
        mk("beta", r"d:\apps\a.exe", None),
        mk("beta args", r"D:\Apps\A.exe", Some("--x")),
    ]);
    assert_eq!(merged.len(), 3);
    assert_eq!(merged[0].name, "Alpha Dup");
    assert_eq!(merged[1].name, "beta args");
    assert_eq!(merged[2].name, "zeta");
}

#[test]
#[cfg(windows)]
fn batch_resolves_real_lnk_targets_via_single_powershell_pass() {
    let dir = TempDirGuard::new("real_lnk");
    let l1 = dir.path().join("J-Flash V9.82.lnk");
    let l2 = dir.path().join("J-Link Commander V9.82.lnk");
    let ps_quote = |p: &Path| p.to_string_lossy().replace('\'', "''");
    let create_ps = format!(
        "$sh = New-Object -ComObject WScript.Shell; \
         $a = $sh.CreateShortcut('{}'); $a.TargetPath = 'D:\\Tools\\JFlash.exe'; $a.Arguments = ''; $a.Save(); \
         $b = $sh.CreateShortcut('{}'); $b.TargetPath = 'D:\\Tools\\JLink.exe'; $b.Arguments = '-log x'; $b.Save();",
        ps_quote(&l1), ps_quote(&l2)
    );
    let status = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &create_ps])
        .status()
        .expect("run powershell to create test lnk");
    assert!(status.success());

    let paths = vec![
        l1.to_string_lossy().to_string(),
        l2.to_string_lossy().to_string(),
    ];
    let infos = resolve_shortcuts_batch(&paths);
    assert_eq!(infos.len(), 2);
    assert_eq!(infos[0].target_path, r"D:\Tools\JFlash.exe");
    assert_eq!(infos[0].name, "J-Flash V9.82");
    assert_eq!(infos[1].target_path, r"D:\Tools\JLink.exe");
    assert_eq!(infos[1].arguments, "-log x");
    assert_eq!(infos[1].working_dir, r"D:\Tools");
}
