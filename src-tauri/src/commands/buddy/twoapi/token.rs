//! 2API 入站访问令牌（2026-12-22 安全加固）。
//!
//! 历史上 2API 显式 `allow_unauthenticated = true`，本机任意进程都能无凭据消耗
//! 当前 WorkBuddy 账号的额度。现在首次使用时生成 64 位随机令牌并落盘
//! （`settings.json` 的 `twoapi_token`），客户端必须以 API Key / Bearer 携带。
//!
//! AI 模块里指向 2API 的供应商（id `workbuddy2api` 或 URL 指向本机 2API 端口）
//! 会把 `api_key` 自动同步成该令牌，避免升级后既有工具链直接 401。

use crate::commands::config::{load_config, mutate_config};
use crate::commands::foundation::secure_random::fresh_proxy_token;

/// 2API 供应商 id（历史约定；也支持按 URL 端口识别复制/改名的供应商）。
const PROVIDER_ID: &str = "workbuddy2api";

/// 纯判定：该供应商是否指向本机 2API。
fn is_2api_provider(id: &str, urls: [&str; 3], port: u16) -> bool {
    if id == PROVIDER_ID {
        return true;
    }
    let port_seg = format!(":{port}");
    urls.iter().any(|url| url.contains(&port_seg))
}

/// 确保配置里已有一枚非空令牌：没有就生成并持久化，随后返回最终生效值。
pub(crate) fn ensure_persisted() -> Result<String, String> {
    let existing = load_config().twoapi_token.trim().to_string();
    if !existing.is_empty() {
        return Ok(existing);
    }
    let generated = fresh_proxy_token()?;
    let mut effective = generated.clone();
    mutate_config(|cfg| {
        let current = cfg.twoapi_token.trim();
        if current.is_empty() {
            cfg.twoapi_token = generated.clone();
        } else {
            effective = current.to_string();
        }
        Ok(())
    })?;
    Ok(effective)
}

/// 把令牌同步到 AI 模块中指向 2API 的供应商 `api_key`，返回改动条数。
pub(crate) fn sync_ai_providers(token: &str) -> Result<usize, String> {
    let port = super::configured_port();
    let mut cfg = crate::commands::ai::config::load_ai_config();
    let mut changed = 0usize;
    for provider in &mut cfg.providers {
        let ours = is_2api_provider(
            &provider.id,
            [
                &provider.openai_url,
                &provider.anthropic_url,
                &provider.google_url,
            ],
            port,
        );
        if ours && provider.api_key != token {
            provider.api_key = token.to_string();
            changed += 1;
        }
    }
    if changed > 0 {
        crate::commands::ai::config::save_ai_config_to_file(&cfg)?;
    }
    Ok(changed)
}

/// 首次使用时的入口：确保持久化令牌，并尽力同步 AI 供应商（同步失败只记日志，
/// 不阻塞 2API 自身的启动/展示）。
pub(crate) fn ensure_and_sync() -> Result<String, String> {
    let token = ensure_persisted()?;
    if let Err(error) = sync_ai_providers(&token) {
        eprintln!("[2api] 访问令牌同步到 AI 供应商失败：{error}");
    }
    Ok(token)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_matching_covers_id_and_local_port_urls() {
        assert!(is_2api_provider("workbuddy2api", ["", "", ""], 8788));
        assert!(is_2api_provider(
            "my-copy",
            ["http://127.0.0.1:8788/v1", "", ""],
            8788
        ));
        assert!(is_2api_provider(
            "my-copy",
            ["", "http://localhost:8788", ""],
            8788
        ));
        assert!(!is_2api_provider(
            "openai",
            ["https://api.openai.com/v1", "", ""],
            8788
        ));
        assert!(!is_2api_provider(
            "other-local",
            ["http://127.0.0.1:8787/v1", "", ""],
            8788
        ));
    }
}
