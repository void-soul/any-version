//! 删除会话「数据库快照备份失败」的用户放行令牌（对齐 WorkDaddy `daemon.js:13017-13049`）。
//!
//! 参考侧语义：
//! - 密钥是**进程级随机 32 字节**（`crypto.randomBytes(32)`），只存在内存里 —— 进程重启即全部失效；
//! - 令牌 = `<13 位毫秒时间戳>.<64 位小写 hex>`，消息串
//!   `session-delete-backup:<范围指纹>:<expiresAt>`，HMAC-SHA256；
//! - 有效期 **5 分钟**，只判「已过期」（不判 not-before）；
//! - 令牌**绑定删除范围**（参考侧用 `previewToken`；我们没有 preview 概念，退化为
//!   `platform + 排序去重后的 ids` 指纹）—— 换一批 id 或换平台必然验签失败；
//! - 校验用常量时间比较；格式不符 / 过期 / 签名错 / 范围变 一律拒绝。
//!
//! 无状态、无单次使用、无 nonce 存储（与参考侧一致）：真正的防重放靠「删完行就没了」。
//!
//! 抽成独立文件的原因：`deletion.rs` 与 `workbuddy_deletion.rs` 都要用，且新语义必须可单测
//! （AUDIT-049：新文件必须 < 500 行）。

use std::sync::OnceLock;

use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};

type HmacSha256 = Hmac<Sha256>;

/// 放行令牌有效期（毫秒）。参考侧是内联字面量 `5 * 60 * 1000`。
pub(super) const BACKUP_CONFIRM_TTL_MS: i64 = 5 * 60 * 1000;

/// 进程级随机密钥：只在内存里，进程重启即失效（与参考侧 `SESSION_DELETE_BACKUP_KEY` 一致）。
static BACKUP_CONFIRM_KEY: OnceLock<[u8; 32]> = OnceLock::new();

fn confirm_key() -> &'static [u8; 32] {
    BACKUP_CONFIRM_KEY.get_or_init(|| {
        let mut key = [0u8; 32];
        getrandom::getrandom(&mut key).expect("生成删除确认密钥失败");
        key
    })
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{:02x}", b)).collect()
}

fn from_hex(text: &str) -> Option<Vec<u8>> {
    if text.len() % 2 != 0 {
        return None;
    }
    (0..text.len() / 2)
        .map(|index| u8::from_str_radix(&text[index * 2..index * 2 + 2], 16).ok())
        .collect()
}

/// 常量时间比较：不按字节提前返回，避免泄露签名前缀。
fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut diff = 0u8;
    for (a, b) in left.iter().zip(right.iter()) {
        diff |= a ^ b;
    }
    diff == 0
}

/// 删除范围指纹：platform + 排序去重后的会话 id。
pub(super) fn range_fingerprint(platform: &str, ids: &[String]) -> String {
    let mut sorted: Vec<&str> = ids
        .iter()
        .map(|id| id.trim())
        .filter(|id| !id.is_empty())
        .collect();
    sorted.sort_unstable();
    sorted.dedup();
    let mut hasher = Sha256::new();
    hasher.update(platform.trim().as_bytes());
    hasher.update(b"\n");
    for id in sorted {
        hasher.update(id.as_bytes());
        hasher.update(b"\n");
    }
    to_hex(&hasher.finalize())
}

fn sign(fingerprint: &str, expires_at: i64) -> Vec<u8> {
    let mut mac =
        <HmacSha256 as Mac>::new_from_slice(confirm_key()).expect("HMAC 密钥长度固定为 32 字节");
    mac.update(b"session-delete-backup:");
    mac.update(fingerprint.as_bytes());
    mac.update(b":");
    mac.update(expires_at.to_string().as_bytes());
    mac.finalize().into_bytes().to_vec()
}

/// 签发放行令牌（备份失败时随报告回给前端）。
pub(super) fn issue_backup_failure_token(fingerprint: &str) -> String {
    let expires_at = now_ms() + BACKUP_CONFIRM_TTL_MS;
    eprintln!(
        "[Buddy 删除放行] 备份失败，已中止删除并签发放行令牌：范围指纹 {}…，{} 秒后过期",
        fingerprint.get(..8).unwrap_or(fingerprint),
        BACKUP_CONFIRM_TTL_MS / 1000
    );
    format!("{}.{}", expires_at, to_hex(&sign(fingerprint, expires_at)))
}

/// 校验失败时记一行原因（真机核对用），返回 `false`。
fn reject(reason: &str) -> bool {
    eprintln!("[Buddy 删除放行] 令牌校验失败：{}", reason);
    false
}

/// 校验放行令牌：格式 / 过期 / 签名 / 范围指纹全部通过才算放行。
pub(super) fn verify_backup_failure_token(token: &str, fingerprint: &str) -> bool {
    let Some((expires_raw, signature_hex)) = token.split_once('.') else {
        return reject("格式错误（缺少 `.` 分隔符）");
    };
    // 格式先卡死：13 位十进制 + 64 位小写 hex（与参考侧正则一致）
    if expires_raw.len() != 13 || !expires_raw.bytes().all(|b| b.is_ascii_digit()) {
        return reject("格式错误（到期时间戳不是 13 位毫秒）");
    }
    if signature_hex.len() != 64
        || !signature_hex
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    {
        return reject("格式错误（签名不是 64 位小写 hex）");
    }
    let Ok(expires_at) = expires_raw.parse::<i64>() else {
        return reject("格式错误（到期时间戳无法解析）");
    };
    // 只判过期方向（签发时间由服务端给，不存在「未来签发」）
    let now = now_ms();
    if expires_at <= now {
        return reject(&format!(
            "已过期（{} 秒前到期）",
            (now - expires_at) / 1000
        ));
    }
    let Some(signature) = from_hex(signature_hex) else {
        return reject("签名无法解码");
    };
    if !constant_time_eq(&signature, &sign(fingerprint, expires_at)) {
        return reject("签名不匹配（令牌被篡改，或删除范围/平台已变化）");
    }
    eprintln!(
        "[Buddy 删除放行] 令牌校验通过：范围指纹 {}…，剩余 {} 秒",
        fingerprint.get(..8).unwrap_or(fingerprint),
        (expires_at - now) / 1000
    );
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn issued_token_verifies_for_the_same_range() {
        let fingerprint = range_fingerprint("codebuddy-cn", &ids(&["a", "b"]));
        let token = issue_backup_failure_token(&fingerprint);
        assert!(verify_backup_failure_token(&token, &fingerprint), "{token}");
    }

    #[test]
    fn token_is_bound_to_platform_and_ids() {
        let fingerprint = range_fingerprint("codebuddy-cn", &ids(&["a", "b"]));
        let token = issue_backup_failure_token(&fingerprint);
        // 换一批 id
        assert!(!verify_backup_failure_token(
            &token,
            &range_fingerprint("codebuddy-cn", &ids(&["a", "c"]))
        ));
        // 换平台
        assert!(!verify_backup_failure_token(
            &token,
            &range_fingerprint("workbuddy", &ids(&["a", "b"]))
        ));
    }

    #[test]
    fn fingerprint_ignores_order_duplicates_and_blank_ids() {
        let left = range_fingerprint("codebuddy-cn", &ids(&["b", "a", "a", "  "]));
        let right = range_fingerprint("codebuddy-cn", &ids(&["a", "b"]));
        assert_eq!(left, right);
    }

    #[test]
    fn expired_token_is_rejected() {
        let fingerprint = range_fingerprint("workbuddy", &ids(&["a"]));
        let expires_at = now_ms() - 1;
        let token = format!("{}.{}", expires_at, to_hex(&sign(&fingerprint, expires_at)));
        assert!(!verify_backup_failure_token(&token, &fingerprint));
    }

    #[test]
    fn tampered_signature_and_malformed_tokens_are_rejected() {
        let fingerprint = range_fingerprint("workbuddy", &ids(&["a"]));
        let token = issue_backup_failure_token(&fingerprint);
        // 改签名的最后一位（格式仍然合法，只能靠验签拦住）
        let mut tampered = token.clone();
        let last = tampered.pop().unwrap();
        tampered.push(if last == '0' { '1' } else { '0' });
        assert!(!verify_backup_failure_token(&tampered, &fingerprint));
        // 格式不符一律拒绝
        let without_separator = token.replace('.', "-");
        for bad in [
            "",
            "abc",
            "1234567890123.short",
            "123456789012.0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
            without_separator.as_str(),
        ] {
            assert!(!verify_backup_failure_token(bad, &fingerprint), "{bad}");
        }
    }

    #[test]
    fn expiry_is_five_minutes_ahead() {
        let fingerprint = range_fingerprint("workbuddy", &ids(&["a"]));
        let token = issue_backup_failure_token(&fingerprint);
        let expires_at: i64 = token.split_once('.').unwrap().0.parse().unwrap();
        let delta = expires_at - now_ms();
        assert!(
            delta > 4 * 60 * 1000 && delta <= BACKUP_CONFIRM_TTL_MS,
            "{delta}"
        );
    }
}
