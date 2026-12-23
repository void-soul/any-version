//! 账号稳定设备头 `X-Machine-ID` / `X-Session-ID`（对齐参考 D 2026-09-15 起的契约）。
//!
//! 派生算法与参考实现 `workbuddy-manager/server/services/realm.py::device_fingerprint_headers`
//! （镜像上游 `deriveAccountStableID`）逐字一致：
//!
//! ```text
//! sha256("wb2a:" + purpose + ":" + uid) 前 18 字节的 hex = 36 字符
//! ```
//!
//! 语义是「每个账号一台固定虚拟设备」：跨重启恒定、账号间互异、同 uid 同用途恒同值。
//! 上游据此识别设备一致性；uid 为空时不注入（匿名请求无设备可言）。
//! 当前仅行程 / 成长中心（`api/travel.rs`）沿用；2API 聊天/刷新与签到/配额自 5.13.2 抓包对齐后不再发送。

use sha2::{Digest, Sha256};

/// 派生账号稳定标识：`sha256("wb2a:{purpose}:{uid}")` 前 18 字节转 hex（36 字符）。
pub(super) fn derive(uid: &str, purpose: &str) -> String {
    let digest = Sha256::digest(format!("wb2a:{purpose}:{}", uid.trim()).as_bytes());
    let mut out = String::with_capacity(36);
    for byte in &digest[..18] {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

/// 返回需要注入的设备头键值对；uid 缺失 / 去空白后为空时不注入任何头。
pub(super) fn pairs(uid: Option<&str>) -> Vec<(&'static str, String)> {
    let Some(uid) = uid.map(str::trim).filter(|value| !value.is_empty()) else {
        return Vec::new();
    };
    vec![
        ("X-Machine-ID", derive(uid, "machine")),
        ("X-Session-ID", derive(uid, "session")),
    ]
}

/// 给 reqwest 请求构建器附加两个设备头（uid 为空时原样返回）。
pub(super) fn attach(mut req: reqwest::RequestBuilder, uid: &str) -> reqwest::RequestBuilder {
    for (key, value) in pairs(Some(uid)) {
        req = req.header(key, value);
    }
    req
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 参考单测 `server/tests/test_outbound_alignment.py::test_derivation_matches_upstream` 的 uid。
    const REF_UID: &str = "76a5e629-dcdf-4c62-8607-e2de2571e26c";

    fn header<'a>(pairs: &'a [(&'static str, String)], name: &str) -> Option<&'a str> {
        pairs
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| value.as_str())
    }

    #[test]
    fn derivation_matches_reference_vector() {
        assert_eq!(
            derive(REF_UID, "machine"),
            "ba07e63a0cf37a1ad34db3b6511fcdf9fea9"
        );
        assert_eq!(
            derive(REF_UID, "session"),
            "d0f41f744fa79608203c6f730241002c744d"
        );
        assert_eq!(derive(REF_UID, "machine").len(), 36);
    }

    #[test]
    fn pairs_are_stable_isolated_and_salted() {
        let first = pairs(Some(REF_UID));
        assert_eq!(first, pairs(Some(REF_UID)), "同 uid 跨调用必须恒定");
        let other = pairs(Some("uid-other"));
        assert_ne!(
            header(&first, "X-Machine-ID"),
            header(&other, "X-Machine-ID")
        );
        assert_ne!(
            header(&first, "X-Machine-ID"),
            header(&first, "X-Session-ID"),
            "machine 与 session 必须按用途盐隔离"
        );
        let trimmed = pairs(Some("  76a5e629-dcdf-4c62-8607-e2de2571e26c  "));
        assert_eq!(trimmed, first, "首尾空白不影响派生");
    }

    #[test]
    fn blank_or_missing_uid_injects_nothing() {
        assert!(pairs(None).is_empty());
        assert!(pairs(Some("")).is_empty());
        assert!(pairs(Some("   ")).is_empty());
    }
}
