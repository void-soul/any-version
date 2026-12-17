//! 运行组件（bin 资产）检测与按需下载。
//!
//! 两个独立压缩包，均托管在同一个 ModelScope 仓库：
//! - `any-version-bin.zip`：ffmpeg / lego / mediamtx / mihomo（顶层为各工具同名目录）
//! - `any-version-ocr.zip`：离线 OCR 环境（顶层为 `ocr/` 目录，内含 ONNX Runtime 与 PP-OCRv6 模型）
//!
//! 首次启动或缺文件时按需下载；OCR 环境解压后再按 SHA-256 校验关键文件，
//! 避免半截/被替换的文件被当成可用环境。

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter};

use crate::commands::screenshot::ocr_offline;
use crate::commands::utils::get_bin_dir;

/// ModelScope 上的运行组件压缩包（含 ffmpeg/lego/mediamtx/mihomo 四个目录）。
/// 不再随 GitHub 发布，改为首次启动按需下载。
/// 注意：ModelScope 的「网页浏览 URL」(/models/.../files/xxx) 返回的是 HTML 页面，
/// 真正的文件流要走 API 端点 /api/v1/models/{owner}/{repo}/repo?Revision={branch}&FilePath={path}，
/// 该端点返回 application/zip + 正确的 Content-Length。
const BIN_ASSETS_URL: &str =
    "https://modelscope.cn/api/v1/models/qedtcx/any-versions/repo?Revision=master&FilePath=any-version-bin.zip";

/// 离线 OCR 环境压缩包（顶层为 `ocr/` 目录，仓库内路径 `ocr/any-version-ocr.zip`），与运行组件同一仓库/下载通道。
const OCR_ASSETS_URL: &str =
    "https://modelscope.cn/api/v1/models/qedtcx/any-versions/repo?Revision=master&FilePath=ocr/any-version-ocr.zip";

/// 需要检测/下载的运行组件工具列表。
const BIN_ASSET_TOOLS: &[&str] = &["ffmpeg", "lego", "mediamtx", "mihomo"];

/// 离线 OCR 环境在缺失工具列表中的名字（对应 `bin/ocr` 目录）。
pub const OCR_ASSET_NAME: &str = "ocr";

/// OCR 关键文件的预期 SHA-256（下载解压后校验）。
const OCR_FILE_HASHES: &[(&str, &str)] = &[
    (
        "onnxruntime.dll",
        "dec964ab1ee36cc9b0ae247d13b376627992fc57dec0454354017ab8fd84f1ea",
    ),
    (
        "onnxruntime_providers_shared.dll",
        "a2b3a50956aa75a9879c8472bc7df4f7a8072bcd2db19a1b7d988e7688f293ef",
    ),
    (
        "PP-OCRv6_det_small.onnx",
        "090f04abcd9d9a7498bc4ebf677e4cb9bdce1fe4197ddb7e529f1ef44e1ff94f",
    ),
    (
        "PP-OCRv6_rec_small.onnx",
        "6f327246b50388f3c176ae304bd95767ea6dc0c9ae92153ef8cbe210b3c14884",
    ),
    (
        "ch_ppocr_mobile_v2.0_cls_mobile.onnx",
        "e47acedf663230f8863ff1ab0e64dd2d82b838fceb5957146dab185a89d6215c",
    ),
];

/// 判断某工具是否已安装：在其 bin 子目录下递归查找任意 .exe 文件。
/// 兼容 lego 的 bin/lego/lego_xxx/lego.exe 多一层版本子目录布局。
pub fn tool_installed(tool: &str) -> bool {
    let dir = get_bin_dir().join(tool);
    if !dir.is_dir() {
        return false;
    }
    has_exe_recursive(&dir, 3)
}

fn has_exe_recursive(dir: &Path, depth: u8) -> bool {
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return false,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() {
            if let Some(ext) = path.extension() {
                if ext.eq_ignore_ascii_case("exe") {
                    return true;
                }
            }
        } else if depth > 0 {
            if has_exe_recursive(&path, depth - 1) {
                return true;
            }
        }
    }
    false
}

/// 离线 OCR 环境是否就绪（bin/ocr 下必需文件齐全且非空）。
pub fn ocr_assets_ready() -> bool {
    ocr_offline::assets_ready(&ocr_offline::default_dir())
}

/// 解析运行组件的安装目录：始终为 data_dir/bin。
pub fn resolve_bin_install_dir() -> PathBuf {
    get_bin_dir()
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BinAssetsStatus {
    /// 缺失的工具名列表（空表示全部就绪）；离线 OCR 环境缺失时包含 `"ocr"`。
    pub missing: Vec<String>,
    /// 是否全部就绪
    pub all_present: bool,
    /// 安装目标目录（用于提示）
    pub install_dir: String,
}

fn missing_assets() -> Vec<String> {
    let mut missing: Vec<String> = BIN_ASSET_TOOLS
        .iter()
        .filter(|&&t| !tool_installed(t))
        .map(|&t| t.to_string())
        .collect();
    if !ocr_assets_ready() {
        missing.push(OCR_ASSET_NAME.to_string());
    }
    missing
}

/// 启动时检测运行组件（ffmpeg/lego/mediamtx/mihomo + 离线 OCR 环境）是否齐全。
#[tauri::command]
pub fn check_bin_assets() -> BinAssetsStatus {
    let missing = missing_assets();
    let install_dir = resolve_bin_install_dir();
    BinAssetsStatus {
        all_present: missing.is_empty(),
        missing,
        install_dir: install_dir.to_string_lossy().to_string(),
    }
}

/// 进度回报负载（前端监听 bin-assets-progress 事件）。
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BinAssetsProgress {
    pub downloaded: u64,
    pub total: u64,
    pub speed_str: String,
    pub phase: String,
}

fn emit_progress(app: &AppHandle, downloaded: u64, total: u64, speed_str: &str, phase: &str) {
    let _ = app.emit(
        "bin-assets-progress",
        BinAssetsProgress {
            downloaded,
            total,
            speed_str: speed_str.to_string(),
            phase: phase.to_string(),
        },
    );
}

/// 下载并解压缺失的运行组件（以及缺失的离线 OCR 环境），期间通过事件回报进度。
#[tauri::command]
pub async fn download_bin_assets(app: AppHandle) -> Result<(), String> {
    let install_dir = resolve_bin_install_dir();
    std::fs::create_dir_all(&install_dir).map_err(|e| e.to_string())?;

    let missing = missing_assets();
    if missing.is_empty() {
        emit_progress(&app, 0, 0, "", "done");
        return Ok(());
    }
    let need_main = missing.iter().any(|m| m != OCR_ASSET_NAME);
    let need_ocr = missing.iter().any(|m| m == OCR_ASSET_NAME);

    // 托盘状态灯：下载/解压期间琥珀（忙碌），函数无论成败退出都自动清除
    let _ = crate::tray::set_tray_status_badge(&app, Some((251, 191, 36)));
    struct BadgeGuard(AppHandle);
    impl Drop for BadgeGuard {
        fn drop(&mut self) {
            let _ = crate::tray::set_tray_status_badge(&self.0, None);
        }
    }
    let _badge = BadgeGuard(app.clone());

    let client = reqwest::Client::builder()
        .user_agent("Any-Version-Manager")
        .connect_timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())?;

    let mut last = (0u64, 0u64);
    if need_main {
        let tmp_zip = install_dir.join("any-version-bin.tmp.zip");
        let result = async {
            let (downloaded, total) = fetch_zip(&app, &client, BIN_ASSETS_URL, &tmp_zip).await?;
            emit_progress(&app, downloaded, total, "", "extracting");
            unzip_to_dir(&tmp_zip, &install_dir)?;
            Ok::<_, String>((downloaded, total))
        }
        .await;
        let _ = std::fs::remove_file(&tmp_zip);
        last = result?;
        // 压缩包刚解压出 mihomo 内核，立即把其中的 geo 数据文件同步到 mihomo 数据目录，
        // 避免核心启动因 data_dir 缺文件而联网下载 MMDB（国内常超时）。
        crate::commands::utils::sync_mihomo_geo();
    }

    if need_ocr {
        let tmp_zip = install_dir.join("any-version-ocr.tmp.zip");
        let result = async {
            let (downloaded, total) = fetch_zip(&app, &client, OCR_ASSETS_URL, &tmp_zip).await?;
            emit_progress(&app, downloaded, total, "", "extracting");
            unzip_to_dir(&tmp_zip, &install_dir)?;
            if let Err(err) = verify_ocr_assets(&install_dir) {
                // 校验失败的文件不能留在 bin/ocr，否则下次启动会误判为已安装。
                let _ = std::fs::remove_dir_all(install_dir.join(OCR_ASSET_NAME));
                return Err(err);
            }
            Ok::<_, String>((downloaded, total))
        }
        .await;
        let _ = std::fs::remove_file(&tmp_zip);
        last = result?;
    }

    emit_progress(&app, last.0, last.1, "", "done");
    Ok(())
}

/// 发起下载并把压缩包流式写入 `tmp_zip`，返回 (已下载字节数, 总字节数)。
/// 失败时清理半截临时文件。
async fn fetch_zip(
    app: &AppHandle,
    client: &reqwest::Client,
    url: &str,
    tmp_zip: &Path,
) -> Result<(u64, u64), String> {
    let result = fetch_zip_inner(app, client, url, tmp_zip).await;
    if result.is_err() {
        let _ = std::fs::remove_file(tmp_zip);
    }
    result
}

async fn fetch_zip_inner(
    app: &AppHandle,
    client: &reqwest::Client,
    url: &str,
    tmp_zip: &Path,
) -> Result<(u64, u64), String> {
    use futures_util::StreamExt;

    emit_progress(app, 0, 0, "", "connecting");
    let res = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("下载请求失败: {}", e))?;
    if !res.status().is_success() {
        return Err(format!("HTTP 请求失败，状态码: {}", res.status()));
    }
    let total = res.content_length().unwrap_or(0);
    let mut file = std::fs::File::create(tmp_zip).map_err(|e| e.to_string())?;
    let mut stream = res.bytes_stream();
    let mut downloaded: u64 = 0;
    let start = Instant::now();

    // 逐块 idle 超时：对端停止发送数据时不能无限等待（AUDIT-031）。
    // 不用整体 timeout，因为大文件下载允许很长时间，只要持续有数据即可。
    const CHUNK_IDLE_TIMEOUT: Duration = Duration::from_secs(30);
    while let Some(item) = tokio::time::timeout(CHUNK_IDLE_TIMEOUT, stream.next())
        .await
        .map_err(|_| "下载超时：30 秒未收到数据，请检查网络后重试".to_string())?
    {
        let chunk = item.map_err(|e| e.to_string())?;
        std::io::Write::write_all(&mut file, &chunk).map_err(|e| e.to_string())?;
        downloaded += chunk.len() as u64;
        let elapsed = start.elapsed().as_secs_f64();
        let speed = if elapsed > 0.0 {
            downloaded as f64 / elapsed
        } else {
            0.0
        };
        emit_progress(app, downloaded, total, &format_speed(speed), "downloading");
    }

    // 校验下载到的确实是 zip（文件头 PK\x03\x04），避免把 HTML 错误页等
    // 当成压缩包解压，报出晦涩的 "Could not find EOCD"。
    let mut sig = [0u8; 4];
    if std::fs::File::open(tmp_zip)
        .and_then(|mut f| f.read_exact(&mut sig))
        .is_err()
        || &sig != b"PK\x03\x04"
    {
        return Err(
            "下载到的文件不是有效的 ZIP 压缩包（可能是 ModelScope 返回了网页或鉴权页），请检查下载地址或网络。"
                .to_string(),
        );
    }
    Ok((downloaded, total))
}

/// 下载解压后校验 OCR 环境文件齐全且 SHA-256 与预期一致。
fn verify_ocr_assets(install_dir: &Path) -> Result<(), String> {
    let dir = install_dir.join(OCR_ASSET_NAME);
    if !ocr_offline::assets_ready(&dir) {
        return Err(format!(
            "OCR 压缩包解压后缺少必需文件（期望 {} 下包含 onnxruntime.dll 与三个 PP-OCRv6 模型），请确认压缩包顶层为 ocr/ 目录",
            dir.display()
        ));
    }
    for (name, expected) in OCR_FILE_HASHES {
        let path = dir.join(name);
        let actual = sha256_file(&path)?;
        if !actual.eq_ignore_ascii_case(expected) {
            return Err(format!(
                "OCR 文件校验失败 {name}：期望 {expected}，实际 {actual}"
            ));
        }
    }
    Ok(())
}

fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file =
        std::fs::File::open(path).map_err(|e| format!("打开 {} 失败: {e}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("读取 {} 失败: {e}", path.display()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    Ok(digest.iter().map(|b| format!("{b:02x}")).collect())
}

/// 解压 zip 到目标目录（bin 包顶层为 ffmpeg/lego/mediamtx/mihomo 目录，OCR 包顶层为 ocr 目录）。
fn unzip_to_dir(zip_path: &Path, dest: &Path) -> Result<(), String> {
    let file = std::fs::File::open(zip_path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("压缩包解析失败: {}", e))?;
    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| format!("读取条目失败: {}", e))?;
        let name = match entry.enclosed_name() {
            Some(n) => n.to_path_buf(),
            None => continue,
        };
        let out_path = dest.join(&name);
        // 防 zip 穿越攻击
        if !out_path.starts_with(dest) {
            continue;
        }
        if entry.is_dir() {
            std::fs::create_dir_all(&out_path).map_err(|e| e.to_string())?;
        } else {
            if let Some(parent) = out_path.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let mut out = std::fs::File::create(&out_path).map_err(|e| e.to_string())?;
            std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// 格式化速度（字节/秒 → 人类可读字符串）。
fn format_speed(bytes_per_sec: f64) -> String {
    let b = bytes_per_sec;
    if b >= 1024.0 * 1024.0 * 1024.0 {
        format!("{:.1} GB/s", b / 1024.0 / 1024.0 / 1024.0)
    } else if b >= 1024.0 * 1024.0 {
        format!("{:.1} MB/s", b / 1024.0 / 1024.0)
    } else if b >= 1024.0 {
        format!("{:.1} KB/s", b / 1024.0)
    } else {
        format!("{:.0} B/s", b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_file_matches_known_vector() {
        let path = std::env::temp_dir().join(format!("kira-sha256-{}.txt", std::process::id()));
        std::fs::write(&path, b"abc").unwrap_or_else(|e| panic!("{e}"));
        let digest = sha256_file(&path).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            digest,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn verify_ocr_assets_rejects_missing_and_mismatched_files() {
        let base = std::env::temp_dir().join(format!("kira-ocr-verify-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let dir = base.join(OCR_ASSET_NAME);
        std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
        let err = verify_ocr_assets(&base).expect_err("缺少文件应报错");
        assert!(err.contains("缺少必需文件"), "{err}");
        for (name, _) in OCR_FILE_HASHES {
            std::fs::write(dir.join(name), b"bad").unwrap_or_else(|e| panic!("{e}"));
        }
        let err = verify_ocr_assets(&base).expect_err("内容不匹配应报错");
        assert!(err.contains("校验失败"), "{err}");
        let _ = std::fs::remove_dir_all(&base);
    }
}
