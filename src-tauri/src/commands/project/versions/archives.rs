use super::*;

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
//  内部工具函数（从 sdk.rs 迁移）
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

/// 临时目录名里的非法字符（Windows 上 `< > : " / \ | ? *` 都不能用）。
pub(super) fn sanitize_dir_component(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches('.').to_string();
    if trimmed.is_empty() {
        "unnamed".to_string()
    } else {
        trimmed
    }
}

/// 陈旧判定：目录的最后修改时间距今超过 `max_age_secs` 就算陈旧。
///
/// 拆成纯函数是为了能直接单测判定规则（造「8 天前」的目录 mtime 在 Windows 上
/// 需要额外的 filetime 依赖，不值得）。
pub(super) fn is_stale(modified_secs: u64, now_secs: u64, max_age_secs: u64) -> bool {
    now_secs.saturating_sub(modified_secs) > max_age_secs
}

/// 清理陈旧的 SDK 临时目录：超过 7 天没动过的才删。
///
/// 只清「名字里带下划线」的目录 —— `.tmp` 下还住着别的模块的目录（如 `ocr-assets`），
/// 不能误删。半截包留着是为了断点续传，所以只清真正放太久的那些。
pub(super) fn cleanup_stale_temp_dirs(temp_root: &Path) {
    const STALE_AGE_SECS: u64 = 7 * 24 * 3600;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let Ok(entries) = fs::read_dir(temp_root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if !path.is_dir() || !name.contains('_') {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let Ok(modified) = meta.modified() else {
            continue;
        };
        let age = modified
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        if is_stale(age, now, STALE_AGE_SECS) {
            let _ = fs::remove_dir_all(&path);
        }
    }
}

/// 创建临时目录，返回 (路径, 清理闭包)。
///
/// 目录名按「项目 + 版本」**固定**（不再用时间戳）：中断后重装能命中同一份半截包，
/// 直接断点续传，不用从头再下一遍（nRF Connect SDK 的工具链单个包就 1 GB，
/// 从头来一次要一两个小时）。
pub(super) fn setup_temp_dir(
    prefix: &str,
    version: &str,
) -> Result<(PathBuf, Box<dyn FnOnce() + Send>), String> {
    let base_dir = get_data_dir();
    let temp_root = base_dir.join(".tmp");
    fs::create_dir_all(&temp_root).map_err(|e| e.to_string())?;

    cleanup_stale_temp_dirs(&temp_root);

    let name = format!(
        "{}_{}",
        sanitize_dir_component(prefix),
        sanitize_dir_component(version)
    );
    let temp_dir = temp_root.join(&name);
    // 复用上一次留下的目录（里面有半截包），所以用 create_dir_all 而不是 create_dir。
    fs::create_dir_all(&temp_dir).map_err(|e| e.to_string())?;

    let cleanup_path = temp_dir.clone();
    let cleanup = move || {
        let _ = fs::remove_dir_all(cleanup_path);
    };

    Ok((temp_dir, Box::new(cleanup)))
}

/// 解压 7z 文件
pub(super) fn extract_7z(src: &Path, dest: &Path) -> Result<(), String> {
    fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    sevenz_rust2::decompress_file(src, dest).map_err(|e| format!("7z 解压失败: {}", e))?;
    Ok(())
}

/// 解压 zip 文件
pub(crate) fn unzip_file(src: &Path, dest: &Path) -> Result<(), String> {
    let file = fs::File::open(src).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;

    for i in 0..archive.len() {
        let mut file = archive.by_index(i).map_err(|e| e.to_string())?;
        let outpath = match file.enclosed_name() {
            Some(path) => dest.join(path.to_owned()),
            None => continue,
        };

        if file
            .name()
            .map_err(|e| format!("读取ZIP文件名失败: {e}"))?
            .ends_with('/')
        {
            fs::create_dir_all(&outpath).map_err(|e| e.to_string())?;
        } else {
            if let Some(p) = outpath.parent() {
                if !p.exists() {
                    fs::create_dir_all(&p).map_err(|e| e.to_string())?;
                }
            }
            let mut outfile = fs::File::create(&outpath).map_err(|e| e.to_string())?;
            std::io::copy(&mut file, &mut outfile).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// 解压 tar.gz 文件
pub(super) fn extract_tar_gz(src: &Path, dest: &Path) -> Result<(), String> {
    let file = fs::File::open(src).map_err(|e| e.to_string())?;
    let tar_gz = flate2::read::GzDecoder::new(file);
    let mut archive = tar::Archive::new(tar_gz);
    archive.unpack(dest).map_err(|e| e.to_string())?;
    Ok(())
}

/// 提取 tar.xz 归档（需要 xz2 依赖）
pub(super) fn extract_tar_xz(src: &Path, dest: &Path) -> Result<(), String> {
    let file = fs::File::open(src).map_err(|e| e.to_string())?;
    let decoder = xz2::read::XzDecoder::new(file);
    let mut archive = tar::Archive::new(decoder);
    archive.unpack(dest).map_err(|e| e.to_string())?;
    Ok(())
}

/// 提取 tar.bz2 归档（需要 bzip2 依赖）
pub(super) fn extract_tar_bz2(src: &Path, dest: &Path) -> Result<(), String> {
    let file = fs::File::open(src).map_err(|e| e.to_string())?;
    let decoder = bzip2::read::BzDecoder::new(file);
    let mut archive = tar::Archive::new(decoder);
    archive.unpack(dest).map_err(|e| e.to_string())?;
    Ok(())
}

/// 提取 MSI 安装包（使用 msiexec /a 行政安装）
pub(super) fn extract_msi(src: &Path, dest: &Path) -> Result<(), String> {
    fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    let dest_str = dest.to_string_lossy().to_string();
    let src_str = src.to_string_lossy().to_string();

    let output = crate::commands::foundation::owned_process::capture(
        "sdk",
        crate::commands::hidden_cmd::hidden_cmd("msiexec").args([
            "/a",
            &src_str,
            "/qn",
            &format!("TARGETDIR={}", dest_str),
        ]),
        std::time::Duration::from_secs(30 * 60),
    )
    .map_err(|e| format!("msiexec 执行失败: {}", e))?;

    if !output.status.success() {
        return Err(format!("MSI 提取失败，退出码: {:?}", output.status.code()));
    }
    Ok(())
}

/// 递归合并 src 目录内容到 dest。同名目录递归合并，同名文件覆盖。
/// max_depth: 最大递归深度，防止循环 junction/symlink 导致栈溢出。
pub(super) fn merge_dir_all_impl(src: &Path, dest: &Path, max_depth: u32) -> Result<(), String> {
    if max_depth == 0 {
        return Err("递归深度超过限制，跳过".to_string());
    }
    fs::create_dir_all(dest).map_err(|e| e.to_string())?;

    let entries = fs::read_dir(src).map_err(|e| e.to_string())?;
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let src_path = entry.path();
        let dest_path = dest.join(entry.file_name());

        if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            // 跳过 junction/symlink 目录，避免循环
            if fs::symlink_metadata(&src_path)
                .map(|m| m.file_type().is_symlink())
                .unwrap_or(false)
            {
                continue;
            }
            merge_dir_all_impl(&src_path, &dest_path, max_depth - 1)?;
        } else {
            if let Some(parent) = dest_path.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            fs::copy(&src_path, &dest_path).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// 递归合并 src 目录内容到 dest（公开接口，默认最大深度 32）。
pub(super) fn merge_dir_all(src: &Path, dest: &Path) -> Result<(), String> {
    merge_dir_all_impl(src, dest, 32)
}

/// 将解压后的内容移动到目标目录。
/// 当 merge_subdirs=true 时，所有子目录内容递归合并到 dest_dir 根下，
/// 使 rustc/cargo/rust-std-* 等分散的组件融合为同一个目录结构。
pub(crate) fn move_extract_to_dest(
    extracted_dir: &Path,
    dest_dir: &Path,
    merge_subdirs: bool,
) -> Result<(), String> {
    let entries = fs::read_dir(extracted_dir)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok())
        .collect::<Vec<_>>();

    let mut src_dir = extracted_dir.to_path_buf();
    if entries.len() == 1 && entries[0].file_type().map(|t| t.is_dir()).unwrap_or(false) {
        src_dir = entries[0].path();
    }

    if dest_dir.exists() {
        fs::remove_dir_all(dest_dir).map_err(|e| e.to_string())?;
    }
    fs::create_dir_all(dest_dir).map_err(|e| e.to_string())?;

    let sub_entries = fs::read_dir(&src_dir)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok());

    if merge_subdirs {
        for entry in sub_entries {
            if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                merge_dir_all(&entry.path(), dest_dir)?;
            } else {
                fs::copy(&entry.path(), &dest_dir.join(entry.file_name()))
                    .map_err(|e| e.to_string())?;
            }
        }
    } else {
        for entry in sub_entries {
            let old_path = entry.path();
            let new_path = dest_dir.join(entry.file_name());

            if fs::rename(&old_path, &new_path).is_err() {
                if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                    crate::commands::cache::copy_dir_all(&old_path, &new_path)
                        .map_err(|e| e.to_string())?;
                } else {
                    fs::copy(&old_path, &new_path).map_err(|e| e.to_string())?;
                }
            }
        }
    }
    Ok(())
}

/// 断点续传的请求头：本地已有 n 字节就请求 `bytes=n-`。
///
/// 纯函数（便于单测）：没有本地数据时不带 Range，服务端会从头返回 200。
pub(super) fn range_header(local_len: u64) -> Option<String> {
    if local_len > 0 {
        Some(format!("bytes={}-", local_len))
    } else {
        None
    }
}

/// 本次响应的总长度 = 断点 + 本次剩余字节。
///
/// 续传时响应的 `Content-Length` 只是剩余部分，不加上断点的话进度条会一直显示很小。
pub(super) fn total_length(remaining: Option<u64>, already: u64) -> u64 {
    remaining.map(|len| len + already).unwrap_or(0)
}

/// 半截包的「来源标记」文件路径：`<目标文件>.url`。
pub(super) fn resume_marker_path(dest: &Path) -> PathBuf {
    let mut raw = dest.as_os_str().to_os_string();
    raw.push(".url");
    PathBuf::from(raw)
}

/// 半截包能不能用来续传：**必须是同一个 URL**。
///
/// 同版本号的下载地址可能被换掉（如 NCS 预览版换了 bundle id），
/// 拿旧 URL 的半截包去续新 URL 会拼出一个坏文件 —— 这种宁可直接重下。
pub(super) fn can_resume(dest: &Path, url: &str) -> bool {
    let marker = resume_marker_path(dest);
    let Ok(saved) = fs::read_to_string(&marker) else {
        // 没有标记：没法确认来源，不续传（从头下更安全）。
        return false;
    };
    saved.trim() == url
}

/// 带进度回调的下载：**支持断点续传 + 自动重试**。
///
/// 为什么必须支持续传：nRF Connect SDK 的工具链包单个就是 1 GB（实测
/// `ncs-toolchain-x86_64-windows-5f5ef0cea0.tar.gz` = 1,015,973,196 字节），
/// 而到 files.nordicsemi.com 的链路实测只有几十~两百 KB/s —— 中途断一次，
/// 从头再来就要一两个小时。服务端支持 Range（`Accept-Ranges: bytes`），
/// 所以本地留半截包、下次接着下才是唯一 sane 的做法。
///
/// 行为：
/// - 目标文件已存在 → 发 `Range: bytes=<已有字节>-`；服务端回 206 就追加写；
///   回 200（服务端忽略 Range）就截断重下。
/// - 断流 / 5xx / 连接失败 → 指数退避后重试，重试时自动带上新的断点。
/// - 目标文件已比远端还大（416）→ 删掉重下；刚好等于远端大小 → 视为已完成。
pub(crate) async fn download_with_progress<F>(
    url: &str,
    dest: &Path,
    on_progress: F,
) -> Result<(), String>
where
    F: Fn(u64, u64, f64),
{
    use futures_util::StreamExt;
    use std::time::Duration;

    /// 单个文件最多尝试的次数（首次 + 重试）。
    const MAX_ATTEMPTS: usize = 4;
    /// 重试退避基数（毫秒），按 2 的幂次增长。
    const RETRY_BASE_MS: u64 = 1500;

    // 下载大文件（如 Rust 200MB+、NCS 工具链 1GB）时不应有短超时
    // connect_timeout 仅限制建立连接的时间，不限制下载总时长
    let client = reqwest::Client::builder()
        .user_agent("Any-Version-Manager")
        .connect_timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())?;

    let start_time = std::time::Instant::now();
    let mut last_error = String::new();

    for attempt in 0..MAX_ATTEMPTS {
        // 本地已有的字节数：首次为 0，之后是上次断流留下的半截包大小。
        let mut done = fs::metadata(dest).map(|m| m.len()).unwrap_or(0);
        if done > 0 && !can_resume(dest, url) {
            // 半截包不是这个 URL 的（或来源不明）→ 丢掉重下，别拼出坏文件。
            let _ = fs::remove_file(dest);
            done = 0;
        }
        if done == 0 {
            // 记录这份半截包的来源（供下次续传时核对）。
            let _ = fs::write(resume_marker_path(dest), url);
        }
        let mut req = client.get(url);
        if let Some(range) = range_header(done) {
            req = req.header(reqwest::header::RANGE, range);
        }
        let res = match req.send().await {
            Ok(res) => res,
            Err(err) => {
                last_error = format!("下载请求失败: {}", err);
                if attempt + 1 < MAX_ATTEMPTS {
                    tokio::time::sleep(Duration::from_millis(RETRY_BASE_MS << attempt)).await;
                    continue;
                }
                return Err(last_error);
            }
        };
        let status = res.status();

        if status == reqwest::StatusCode::RANGE_NOT_SATISFIABLE {
            // 416：本地文件已经 ≥ 远端大小。
            let local = fs::metadata(dest).map(|m| m.len()).unwrap_or(0);
            if let Some(remote) = remote_content_length(&client, url).await {
                if local >= remote {
                    // 已经下完了（上次正好卡在最后一个字节之后）。
                    on_progress(local, local, 0.0);
                    return Ok(());
                }
            }
            // 本地比远端还大 = 脏数据，删掉重下。
            let _ = fs::remove_file(dest);
            last_error = format!("本地文件({} 字节)比远端还大，已重置后重试", local);
            if attempt + 1 < MAX_ATTEMPTS {
                tokio::time::sleep(Duration::from_millis(RETRY_BASE_MS << attempt)).await;
                continue;
            }
            return Err(last_error);
        }

        if !status.is_success() {
            last_error = format!("HTTP 请求失败，状态码: {}", status);
            // 保留返回给前端的错误文案；把实际 URL 留在日志里便于定位上游 404
            eprintln!("[SDK Download] 下载失败: url={}, status={}", url, status);
            if attempt + 1 < MAX_ATTEMPTS {
                tokio::time::sleep(Duration::from_millis(RETRY_BASE_MS << attempt)).await;
                continue;
            }
            return Err(last_error);
        }

        // 206 = 续传成功（追加写）；200 = 服务端忽略了 Range，只能从头下。
        let append = status == reqwest::StatusCode::PARTIAL_CONTENT;
        if !append {
            done = 0;
        }
        let total = total_length(res.content_length(), done);

        let mut opts = fs::OpenOptions::new();
        opts.create(true).write(true);
        if append {
            opts.append(true);
        } else {
            opts.truncate(true);
        }
        let mut file = opts.open(dest).map_err(|e| e.to_string())?;

        let mut stream = res.bytes_stream();
        let mut got = done;
        let mut interrupted: Option<String> = None;
        while let Some(item) = stream.next().await {
            match item {
                Ok(chunk) => {
                    if let Err(e) = std::io::Write::write_all(&mut file, &chunk) {
                        interrupted = Some(format!("写入文件失败: {}", e));
                        break;
                    }
                    got += chunk.len() as u64;
                    let elapsed = start_time.elapsed().as_secs_f64();
                    let speed = if elapsed > 0.0 {
                        got as f64 / elapsed
                    } else {
                        0.0
                    };
                    on_progress(got, total, speed);
                }
                Err(err) => {
                    interrupted = Some(format!("下载中断: {}", err));
                    break;
                }
            }
        }
        // 落盘，保证下次续传时读到的长度是准的。
        let _ = std::io::Write::flush(&mut file);
        let _ = file.sync_all();
        drop(file);

        match interrupted {
            None => return Ok(()),
            Some(err) => {
                last_error = err;
                // 半截包留在 dest：重试（以及下次重装）都从断点继续。
                if attempt + 1 < MAX_ATTEMPTS {
                    tokio::time::sleep(Duration::from_millis(RETRY_BASE_MS << attempt)).await;
                    continue;
                }
                return Err(last_error);
            }
        }
    }
    Err(last_error)
}

/// 远端文件大小（字节）；拿不到就返回 None（不阻塞主流程）。
async fn remote_content_length(client: &reqwest::Client, url: &str) -> Option<u64> {
    let res = client.head(url).send().await.ok()?;
    res.headers()
        .get(reqwest::header::CONTENT_LENGTH)?
        .to_str()
        .ok()?
        .parse()
        .ok()
}
