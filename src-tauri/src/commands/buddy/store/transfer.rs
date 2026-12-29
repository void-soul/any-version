//! 账号 JSON 导出 / 导入（含本地备注 remark 往返）。
use super::*;

/// 导出账号为 JSON 数组字符串；非空备注写入 `remark` 字段（备注独立存 `<platform>_remarks.json`）。
pub fn export_accounts(platform: BuddyPlatform, account_ids: &[String]) -> Result<String, String> {
    let remarks = load_account_remarks(platform)?;
    let mut exported = Vec::with_capacity(account_ids.len());
    for id in account_ids {
        let Some(account) = load_account(platform, id) else {
            continue;
        };
        let mut value = serde_json::to_value(&account).map_err(|e| format!("导出失败: {}", e))?;
        let remark = remarks
            .get(&account.id)
            .map(|value| value.trim())
            .filter(|value| !value.is_empty());
        if let (Some(object), Some(remark)) = (value.as_object_mut(), remark) {
            object.insert(
                "remark".to_string(),
                serde_json::Value::String(remark.to_string()),
            );
        }
        exported.push(value);
    }
    serde_json::to_string_pretty(&exported).map_err(|e| format!("导出失败: {}", e))
}

/// 解析账号 JSON（纯函数，不落库；落库见 `import_accounts`）。
///
/// 兼容性（JSON 本身有效但导入失败的常见原因）：
/// - UTF-8 BOM / UTF-16 编码（先按字节解码）
/// - 顶层为对象 `{"accounts": [...]}` 或单个账号对象，而非纯数组
/// - 缺少可选字段（platform / id / createdAt / lastUsed）时自动补全
pub fn parse_accounts_json(
    platform: BuddyPlatform,
    json_content: &str,
) -> Result<Vec<BuddyAccount>, String> {
    Ok(parse_accounts_json_with_remarks(platform, json_content)?
        .into_iter()
        .map(|(account, _)| account)
        .collect())
}

fn parse_accounts_json_with_remarks(
    platform: BuddyPlatform,
    json_content: &str,
) -> Result<Vec<(BuddyAccount, Option<String>)>, String> {
    // 1) 编码归一化：按字节识别 BOM/UTF-16，非 UTF-8 回退 GBK
    let content = if json_content.chars().any(|c| c == '\u{0}') {
        // 内容疑似以原始字节形式传入（含 NUL），按字节解码
        crate::commands::file_io::decode_text_bytes(json_content.as_bytes())
    } else {
        json_content.trim_start_matches('\u{feff}').to_string()
    };

    // 2) 结构归一化：数组 | 单个对象 | {"accounts":[...]} 等包装
    let value: serde_json::Value =
        serde_json::from_str(&content).map_err(|e| format!("解析导入 JSON 失败: {}", e))?;
    let items: Vec<serde_json::Value> = match value {
        serde_json::Value::Array(arr) => arr,
        serde_json::Value::Object(obj) => {
            let mut wrapped = None;
            for key in ["accounts", "data", "items", "list", "records"] {
                if let Some(serde_json::Value::Array(arr)) = obj.get(key) {
                    wrapped = Some(arr.clone());
                    break;
                }
            }
            wrapped.unwrap_or_else(|| vec![serde_json::Value::Object(obj)])
        }
        _ => return Err("导入 JSON 顶层既不是数组也不是对象".to_string()),
    };

    if items.is_empty() {
        return Ok(Vec::new());
    }

    // 3) 逐条补全可选字段后解析
    let now = chrono::Utc::now().timestamp();
    let mut imported = Vec::new();
    for (idx, item) in items.into_iter().enumerate() {
        let mut obj = match item {
            serde_json::Value::Object(o) => o,
            _ => {
                return Err(format!(
                    "导入 JSON 第 {} 个条目不是对象（可能混入了非账号数据）",
                    idx + 1
                ))
            }
        };

        // snake_case → camelCase（兼容手写/其它工具导出的键名，如 access_token → accessToken）
        let mut camel: serde_json::Map<String, serde_json::Value> = serde_json::Map::new();
        for (k, v) in obj.into_iter() {
            if k.contains('_') {
                let mut out = String::with_capacity(k.len());
                let mut upper_next = false;
                for c in k.chars() {
                    if c == '_' {
                        upper_next = true;
                    } else if upper_next {
                        out.push(c.to_ascii_uppercase());
                        upper_next = false;
                    } else {
                        out.push(c);
                    }
                }
                camel.insert(out, v);
            } else {
                camel.insert(k, v);
            }
        }
        obj = camel;

        // platform：缺省为当前目标平台
        if obj
            .get("platform")
            .map(|v| v.as_str().map(|s| s.trim().is_empty()).unwrap_or(true))
            .unwrap_or(true)
        {
            obj.insert(
                "platform".to_string(),
                serde_json::Value::String(platform.as_str().to_string()),
            );
        }
        // createdAt / lastUsed：缺省为当前时间
        obj.entry("createdAt")
            .or_insert_with(|| serde_json::json!(now));
        obj.entry("lastUsed")
            .or_insert_with(|| serde_json::json!(now));
        // id：缺失/为空时按 email/uid 生成稳定 id
        let id_empty = obj
            .get("id")
            .map(|v| v.as_str().map(|s| s.trim().is_empty()).unwrap_or(true))
            .unwrap_or(true);
        if id_empty {
            let seed = obj
                .get("email")
                .or_else(|| obj.get("uid"))
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .map(|s| s.trim().to_lowercase())
                .unwrap_or_else(|| format!("import_{}_{}", platform.as_str(), idx + 1));
            let generated = format!("{}_{:x}", platform.as_str(), md5::compute(seed.as_bytes()));
            obj.insert("id".to_string(), serde_json::Value::String(generated));
        }

        // remark 独立存 remarks.json，不进 BuddyAccount；导入时取出供落库后回写。
        let remark = obj
            .remove("remark")
            .and_then(|value| value.as_str().map(str::trim).map(str::to_string))
            .filter(|value| !value.is_empty());
        let mut account: BuddyAccount = serde_json::from_value(serde_json::Value::Object(obj))
            .map_err(|e| format!("解析导入 JSON 第 {} 个账号失败: {}", idx + 1, e))?;
        account.platform = platform.as_str().to_string();
        imported.push((account, remark));
    }
    Ok(imported)
}

/// Validate the entire import before writing any account (also used by third-party imports).
pub fn validate_accounts(accounts: &[BuddyAccount]) -> Result<(), String> {
    for (index, account) in accounts.iter().enumerate() {
        validate_account(account).map_err(|e| format!("导入第 {} 个账号无效: {}", index + 1, e))?;
    }
    Ok(())
}

/// 导入账号 JSON 并落库（解析复用 `parse_accounts_json`，按 uid/email 去重）。
/// 导出文件携带的备注在落库后写回 remarks.json；文件未带备注时保留账号已有备注。
pub fn import_accounts(
    platform: BuddyPlatform,
    json_content: &str,
) -> Result<Vec<BuddyAccount>, String> {
    let parsed = parse_accounts_json_with_remarks(platform, json_content)?;
    for (index, (account, _)) in parsed.iter().enumerate() {
        validate_account(account).map_err(|e| format!("导入第 {} 个账号无效: {}", index + 1, e))?;
    }
    let mut saved = Vec::with_capacity(parsed.len());
    for (account, remark) in parsed {
        let upserted = upsert_account(platform, account)?;
        if let Some(remark) = remark {
            set_account_remark(platform, &upserted.id, &remark)?;
        }
        saved.push(upserted);
    }
    Ok(saved)
}
