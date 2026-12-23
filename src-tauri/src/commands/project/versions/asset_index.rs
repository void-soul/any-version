//! 通用「JSON 资源索引」下载解析器（`github_asset` 的非 GitHub 版本）。
//!
//! 为什么要另起一份机制：`download_url_template` 只能拼「版本号能推出来」的文件名，
//! `github_asset` 又只认 GitHub release 的 assets。Nordic 的 Artifactory 用的是
//! 另一套索引格式（版本在 `key`、文件名在 `metadata.filename`），两边都套不上，
//! 模板只能拼出 404。
//!
//! 配置（`projects/<id>/config.json` 的 `asset_index`）：
//! - `url`            : 索引 JSON 地址（必填）
//! - `version_field`  : 版本字段，点号路径（默认 `version`）
//! - `file_field`     : 文件名字段，点号路径（必填）
//! - `file_field_alt` : 文件名字段的备用写法（同一份索引里两种条目格式时用）
//! - `url_prefix`     : 文件名前缀，与文件名拼成最终下载地址
//! - `array_field`    : 索引是对象时，条目数组所在字段
//! - `file_ext`       : 下载文件扩展名（缺省从文件名推断）

use super::*;

/// 按点号路径取值：`"metadata.filename"` → `value["metadata"]["filename"]`。
fn pick_path<'a>(value: &'a serde_json::Value, path: &str) -> Option<&'a serde_json::Value> {
    let mut current = value;
    for segment in path.split('.') {
        if segment.is_empty() {
            continue;
        }
        current = current.get(segment)?;
    }
    Some(current)
}

/// 按点号路径取字符串值。
fn pick_str_by_path<'a>(value: &'a serde_json::Value, path: &str) -> Option<&'a str> {
    pick_path(value, path).and_then(|v| v.as_str())
}

/// 从索引条目里取文件名。
///
/// 两种常见形态都要认：
/// 1. 条目里直接有该字段（或点号路径指向的对象里）；
/// 2. 条目里有个数组字段，文件名在**数组元素**里（Nordic 的 NCS v2 索引就是
///    `{"version": "v2.0.0", "toolchains": [{"name": "...tar.gz"}]}`）。
fn pick_file_name(entry: &serde_json::Value, field: &str) -> Option<String> {
    if let Some(name) = pick_str_by_path(entry, field) {
        return Some(name.to_string());
    }
    if let Some(obj) = entry.as_object() {
        for value in obj.values() {
            let Some(items) = value.as_array() else {
                continue;
            };
            for item in items {
                if let Some(name) = pick_str_by_path(item, field) {
                    return Some(name.to_string());
                }
            }
        }
    }
    None
}

/// 版本号归一化：去空白、去前导 `v`（`v3.4.3` 与 `3.4.3` 视为同一个版本）。
fn normalize_version(version: &str) -> String {
    version
        .trim()
        .trim_start_matches('v')
        .split(' ')
        .next()
        .unwrap_or("")
        .trim()
        .to_string()
}

/// 从文件名推断扩展名（`.tar.gz` 要整体识别，否则只会剩下 `gz`）。
fn guess_file_ext(file_name: &str) -> String {
    for compound in [".tar.gz", ".tar.xz", ".tar.bz2", ".tar.zst"] {
        if file_name.to_ascii_lowercase().ends_with(compound) {
            return compound.trim_start_matches('.').to_string();
        }
    }
    file_name
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .unwrap_or_else(|| "zip".to_string())
}

/// 取 JSON（最多 3 次重试，指数退避）。
///
/// 刻意不复用 `remote.rs` 里的 `get_github_json`：那个函数带 GitHub 专属的
/// 令牌与状态码提示，塞进非 GitHub 的场景只会让提示语对不上；
/// 而 `remote.rs` 是行数基线文件（不得增长），把通用取数抽到那里会顶破基线。
async fn fetch_json(url: &str) -> Result<serde_json::Value, String> {
    let client = reqwest::Client::builder()
        .user_agent("Any-Version-Manager")
        .connect_timeout(std::time::Duration::from_secs(15))
        .timeout(std::time::Duration::from_secs(60))
        .build()
        .map_err(|e| e.to_string())?;

    let mut last_error = String::new();
    for attempt in 0..3 {
        if attempt > 0 {
            tokio::time::sleep(std::time::Duration::from_secs(1 << (attempt - 1))).await;
        }
        match client.get(url).send().await {
            Ok(resp) => {
                let status = resp.status();
                if !status.is_success() {
                    last_error = format!(
                        "HTTP {} ({})，索引地址可能已失效",
                        status.as_u16(),
                        status.canonical_reason().unwrap_or("未知")
                    );
                    continue;
                }
                let text = resp.text().await.map_err(|e| e.to_string())?;
                return serde_json::from_str::<serde_json::Value>(&text).map_err(|e| {
                    let preview: String = text.chars().take(200).collect();
                    format!("JSON 解析失败: {}，响应预览: {}", e, preview)
                });
            }
            Err(e) => {
                last_error = format!("网络请求失败: {}", e);
            }
        }
    }
    Err(last_error)
}

/// 配了 `asset_index` 的托管物：打 JSON 资源索引，按版本挑出真实下载 URL。
///
/// 返回 `Ok(None)` 表示这个托管物没配 `asset_index`，调用方应走 URL 模板那条老路。
pub(super) async fn async_resolve_asset_index(
    project_id: &str,
    version: &str,
) -> Result<Option<DownloadInfo>, String> {
    let Some(def) = crate::commands::project::registry::find_by_id(project_id) else {
        return Ok(None);
    };
    let Some(cfg) = def.asset_index.as_ref() else {
        return Ok(None);
    };
    let index_url = cfg
        .get("url")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "asset_index 缺少 url".to_string())?;
    let version_field = cfg
        .get("version_field")
        .and_then(|v| v.as_str())
        .unwrap_or("version");
    let file_field = cfg
        .get("file_field")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "asset_index 缺少 file_field".to_string())?;
    let file_field_alt = cfg.get("file_field_alt").and_then(|v| v.as_str());
    let url_prefix = cfg.get("url_prefix").and_then(|v| v.as_str()).unwrap_or("");
    let array_field = cfg.get("array_field").and_then(|v| v.as_str());

    let body = fetch_json(index_url).await?;
    let items: Vec<serde_json::Value> = match body.as_array() {
        Some(arr) => arr.clone(),
        None => match array_field {
            Some(field) => body
                .get(field)
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default(),
            None => Vec::new(),
        },
    };
    if items.is_empty() {
        return Err(format!("资源索引里没有可用的条目: {}", index_url));
    }

    let wanted = normalize_version(version);
    let mut candidates: Vec<&serde_json::Value> = Vec::new();
    for item in &items {
        let Some(raw) = pick_str_by_path(item, version_field) else {
            continue;
        };
        if normalize_version(raw) == wanted {
            candidates.push(item);
        }
    }
    if candidates.is_empty() {
        return Err(format!(
            "资源索引里没有版本 {} 的条目（索引: {}）",
            version, index_url
        ));
    }

    let mut file_name: Option<String> = None;
    for item in &candidates {
        if let Some(name) = pick_file_name(item, file_field) {
            file_name = Some(name);
            break;
        }
        if let Some(alt) = file_field_alt {
            if let Some(name) = pick_file_name(item, alt) {
                file_name = Some(name);
                break;
            }
        }
    }
    let file_name = file_name.ok_or_else(|| {
        format!(
            "版本 {} 的条目里找不到文件名字段（{}/{}）",
            version,
            file_field,
            file_field_alt.unwrap_or("-")
        )
    })?;

    let url = if file_name.starts_with("http://") || file_name.starts_with("https://") {
        file_name.clone()
    } else {
        format!("{}{}", url_prefix, file_name)
    };
    let file_ext = cfg
        .get("file_ext")
        .and_then(|v| v.as_str())
        .map(String::from)
        .unwrap_or_else(|| guess_file_ext(&file_name));
    let version_clean = version.trim_start_matches('v').to_string();
    let extract_subdir = def
        .extract_subdir
        .as_ref()
        .map(|s| s.replace("{version}", &version_clean));

    Ok(Some(DownloadInfo {
        url,
        file_ext,
        extract_subdir,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 索引里的文件名带不可推导的 ID 时，模板拼不出来，只能靠索引解析。
    #[test]
    fn picks_file_name_from_nested_path() {
        let entry = serde_json::json!({
            "key": "v3.4.3",
            "metadata": { "filename": "ncs-toolchain-x86_64-windows-5f5ef0cea0.tar.gz" }
        });
        assert_eq!(
            pick_file_name(&entry, "metadata.filename").as_deref(),
            Some("ncs-toolchain-x86_64-windows-5f5ef0cea0.tar.gz")
        );
    }

    /// 文件名在数组元素里（NCS v2 索引的 toolchains[]）也要能取到。
    #[test]
    fn picks_file_name_from_array_element() {
        let entry = serde_json::json!({
            "version": "v2.0.0",
            "toolchains": [{ "name": "ncs-toolchain-windows-x86_64-v2.0.0-20220602T091202-9389261.tar.gz" }]
        });
        assert_eq!(
            pick_file_name(&entry, "name").as_deref(),
            Some("ncs-toolchain-windows-x86_64-v2.0.0-20220602T091202-9389261.tar.gz")
        );
    }

    #[test]
    fn version_normalization_ignores_v_prefix() {
        assert_eq!(normalize_version("v3.4.3"), "3.4.3");
        assert_eq!(normalize_version(" 3.4.3 "), "3.4.3");
        assert_eq!(normalize_version("v3.4.3 (LTS)"), "3.4.3");
    }

    #[test]
    fn file_ext_inference_keeps_compound_suffix() {
        assert_eq!(guess_file_ext("a.tar.gz"), "tar.gz");
        assert_eq!(guess_file_ext("a.zip"), "zip");
        assert_eq!(guess_file_ext("noext"), "zip");
    }
}
