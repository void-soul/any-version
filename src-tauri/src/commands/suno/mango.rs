use super::*;

use aes::cipher::{generic_array::GenericArray, BlockEncrypt, KeyInit};
use aes::Aes128;
use aes_gcm::aead::{Aead, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use sha2::{Digest, Sha256};

/// Suno「mango」许可证接口（新版 Service Worker 播放加密 m4a 的密钥来源，匿名可调）。
pub(super) const MANGO_RIGHTS_URL: &str = "https://studio-api-prod.suno.com/api/mango/rights";

/// 匿名许可证返回 `{key, iv, glt}`：
/// - 主密钥 = SHA-256(glt 的 UTF-8 字节)，作为 AES-256-GCM 密钥；
/// - `key`/`iv` 的 base64 解码格式均为 `nonce(12) || ciphertext || tag(16)`；
/// - GCM 的 AAD 是歌曲 `content_id` 的 UTF-8 字节（换 id 解不开）。
pub(super) fn unwrap_content_key_and_iv(
    license: &serde_json::Value,
    content_id: &str,
) -> Result<([u8; 16], [u8; 16]), String> {
    let glt = license.get("glt").and_then(|v| v.as_str()).unwrap_or("");
    if glt.is_empty() {
        return Err("许可证缺少 glt 字段（匿名播放凭证）".to_string());
    }
    let master: [u8; 32] = Sha256::digest(glt.as_bytes()).into();
    let cipher =
        Aes256Gcm::new_from_slice(&master).map_err(|e| format!("初始化许可证解密密钥失败: {e}"))?;

    let key_bytes = unwrap_field(&cipher, license, "key", content_id)?;
    let iv_bytes = unwrap_field(&cipher, license, "iv", content_id)?;
    let key: [u8; 16] = key_bytes
        .try_into()
        .map_err(|_| "解包出的内容 key 长度不是 16 字节".to_string())?;
    let iv: [u8; 16] = iv_bytes
        .try_into()
        .map_err(|_| "解包出的内容 IV 长度不是 16 字节".to_string())?;
    Ok((key, iv))
}

fn unwrap_field(
    cipher: &Aes256Gcm,
    license: &serde_json::Value,
    field: &str,
    content_id: &str,
) -> Result<Vec<u8>, String> {
    let b64 = license
        .get(field)
        .and_then(|v| v.as_str())
        .ok_or_else(|| format!("许可证缺少 {field} 字段"))?;
    let raw = base64::engine::general_purpose::STANDARD
        .decode(b64)
        .map_err(|e| format!("许可证 {field} base64 解码失败: {e}"))?;
    if raw.len() < 12 + 16 {
        return Err(format!("许可证 {field} 长度异常（{} 字节）", raw.len()));
    }
    let nonce = Nonce::from_slice(&raw[..12]);
    // RustCrypto Aead::decrypt 期望 ciphertext‖tag 拼接，与 raw[12..] 完全同构
    cipher
        .decrypt(
            nonce,
            Payload {
                msg: &raw[12..],
                aad: content_id.as_bytes(),
            },
        )
        .map_err(|_| format!("解包许可证 {field} 失败（AES-GCM 校验不通过）"))
}

/// AES-128-CTR 解密：初始 128 位大端计数器为 `iv`，每 16 字节块大端自增 1。
/// 与 Suno SW `Yt(iv, blockIndex)` 及浏览器标准 AES-CTR 完全一致；尾部不足 16 字节按剩余长度异或。
pub(super) fn decrypt_aes128_ctr(data: &[u8], key: &[u8; 16], iv: &[u8; 16]) -> Vec<u8> {
    let cipher = Aes128::new(GenericArray::from_slice(key));
    let mut counter = *iv;
    let mut out = data.to_vec();
    for chunk in out.chunks_mut(16) {
        let mut keystream = counter;
        cipher.encrypt_block(GenericArray::from_mut_slice(&mut keystream));
        for (byte, ks) in chunk.iter_mut().zip(keystream.iter()) {
            *byte ^= *ks;
        }
        for b in counter.iter_mut().rev() {
            *b = b.wrapping_add(1);
            if *b != 0 {
                break;
            }
        }
    }
    out
}

/// 是否已是未加密的音频容器头：MP4/M4A 的 `ftyp` 在偏移 4 处，或 WebM 的 EBML 魔数。
pub(super) fn is_plain_audio_container(head: &[u8]) -> bool {
    (head.len() >= 8 && &head[4..8] == b"ftyp")
        || (head.len() >= 4 && head[..4] == [0x1A, 0x45, 0xDF, 0xA3])
}

/// 向许可证服务申请某首歌曲的内容 key/iv。调用方传入代理客户端，失败时可换直连客户端重试。
pub(super) async fn fetch_content_key(
    client: &reqwest::Client,
    content_id: &str,
) -> Result<([u8; 16], [u8; 16]), String> {
    let resp = client
        .post(MANGO_RIGHTS_URL)
        .header("Origin", "https://suno.com")
        .header("Referer", "https://suno.com/")
        .json(&serde_json::json!({
            "content_params": { "content_id": content_id, "content_type": "clip" }
        }))
        .send()
        .await
        .map_err(|e| format!("请求音频许可证失败: {e}"))?;
    let status = resp.status();
    let bytes = read_page_bytes(resp, 1024 * 1024).await?;
    if !status.is_success() {
        let snippet: String = String::from_utf8_lossy(&bytes).chars().take(160).collect();
        return Err(format!("音频许可证接口返回 HTTP {status}: {snippet}"));
    }
    let json: serde_json::Value =
        serde_json::from_slice(&bytes).map_err(|e| format!("解析音频许可证 JSON 失败: {e}"))?;
    unwrap_content_key_and_iv(&json, content_id)
}
