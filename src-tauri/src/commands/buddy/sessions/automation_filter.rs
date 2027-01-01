//! 后台自动化会话过滤（`is_background_automation`）。
//!
//! 参考侧 WorkDaddy 在**五处**会话查询/复制里都带同一个条件：
//! `COALESCE(is_background_automation, 0) = 0`（`daemon.js:5360/5480/5973/6022/6276`，
//! 删除侧还有 12366/12442/12857/12885/12947/13010）。语义是：**缺失 / null / 空串 = 0 = 正常会话**，
//! 只有明确为真才排除。
//!
//! 我们此前**根本没读这一列**（`our-features.md` 第 23 行旧说法「我们表无此列」是错的 —— 列在
//! `workbuddy.db` 的 sessions 表与 vscdb 的 session JSON 里都有），于是后台自动化产生的会话
//! 既会出现在列表里，也会被切号合并复制到目标账号。
//!
//! 抽成独立文件的原因：`sessions/readers.rs` 与 `session_transfer/codebuddy/merge.rs` 都要用，
//! 而 `session_sync.rs` 在存量白名单里（只许收缩），不能往里加（AUDIT-049）。

use serde_json::Value;

/// 该会话记录是否被标记为「后台自动化」产生的会话。
///
/// 认两种命名（vscdb JSON 用 camelCase，SQLite 列用 snake_case）与三种取值形态
/// （bool / 数字 / 字符串），缺失一律按 `false`（= 参考侧 `COALESCE(...,0)`）。
pub(crate) fn is_background_automation(value: &Value) -> bool {
    for key in ["isBackgroundAutomation", "is_background_automation"] {
        let Some(raw) = value.get(key) else {
            continue;
        };
        return match raw {
            Value::Bool(flag) => *flag,
            Value::Number(number) => number.as_f64().is_some_and(|n| n != 0.0),
            Value::String(text) => {
                let trimmed = text.trim();
                trimmed == "1" || trimmed.eq_ignore_ascii_case("true")
            }
            // null / 数组 / 对象：按未知处理，不排除（与 COALESCE(...,0) 一致）
            _ => false,
        };
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn missing_or_null_means_normal_session() {
        assert!(!is_background_automation(&json!({})));
        assert!(!is_background_automation(
            &json!({"isBackgroundAutomation": null})
        ));
        assert!(!is_background_automation(
            &json!({"is_background_automation": ""})
        ));
        assert!(!is_background_automation(
            &json!({"isBackgroundAutomation": 0})
        ));
        assert!(!is_background_automation(
            &json!({"isBackgroundAutomation": false})
        ));
        assert!(!is_background_automation(
            &json!({"isBackgroundAutomation": "0"})
        ));
    }

    #[test]
    fn truthy_forms_are_all_recognised() {
        assert!(is_background_automation(
            &json!({"isBackgroundAutomation": true})
        ));
        assert!(is_background_automation(
            &json!({"isBackgroundAutomation": 1})
        ));
        assert!(is_background_automation(
            &json!({"is_background_automation": 1})
        ));
        assert!(is_background_automation(
            &json!({"isBackgroundAutomation": "1"})
        ));
        assert!(is_background_automation(
            &json!({"isBackgroundAutomation": " true "})
        ));
        assert!(is_background_automation(
            &json!({"isBackgroundAutomation": "TRUE"})
        ));
        // camelCase 优先：两个键同时存在时以 camelCase 为准（与 vscdb 实际字段一致）
        assert!(is_background_automation(&json!({
            "isBackgroundAutomation": 1,
            "is_background_automation": 0
        })));
    }

    #[test]
    fn unrelated_shapes_do_not_panic() {
        assert!(!is_background_automation(
            &json!({"isBackgroundAutomation": []})
        ));
        assert!(!is_background_automation(
            &json!({"isBackgroundAutomation": {}})
        ));
        assert!(!is_background_automation(&json!([1, 2, 3])));
        assert!(!is_background_automation(&json!(null)));
    }
}
