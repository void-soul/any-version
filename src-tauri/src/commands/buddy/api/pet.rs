//! 成长计划 Buddy（宠物）领养相关接口与自动领养流程。
//!
//! 背景（2026-12-31 真机抓包 + 实测）：未领取 Buddy 的账号调用
//! `/activity/growth/buddy/travel/depart` 会得到 HTTP 403 + JSON
//! `{"code":403,"msg":"no active buddy"}`。旧实现把所有 401/403 都判成
//! `AUTH_EXPIRED`，日志误导成「令牌已失效」。
//!
//! 官方 H5 的领养流程（抓包实测）：
//! 1. 任务 `first_buddy`（「领取一只 Buddy」）状态为 `completed`；
//! 2. `POST /activity/growth/buddy/agreement` `{"agree":true}` 同意领取协议；
//! 3. `POST /activity/growth/buddy/first`（空 body）领取首只 Buddy（300 积分 + 8 能量）；
//! 4. `POST /activity/growth/buddy/switch` `{"instance_id":N}` 设为当前 Buddy；
//! 之后才能正常 `travel/depart`。
//!
//! 未完成的账号需要用户在 WorkBuddy 新建任务并发起对话（`first_buddy` 的任务描述），
//! 这里只负责自动接取任务（`not_accepted` 时）并返回明确的待办提示。

use reqwest::Method;
use serde_json::{json, Value};

use super::travel::{travel_request, AUTH_EXPIRED_PREFIX};

/// 账号尚无当前 Buddy（宠物）的独立错误前缀。
///
/// 与 [`AUTH_EXPIRED_PREFIX`] 区分：令牌有效，只是 `/travel/depart` 返回
/// HTTP 403 + `{"code":403,"msg":"no active buddy"}`，刷新登录态没有意义。
pub const TRAVEL_NO_BUDDY_PREFIX: &str = "TRAVEL_NO_BUDDY:";

/// 401/403 响应体是否为「账号尚无当前 Buddy」（官方：`no active buddy`）。
pub(super) fn is_no_buddy_body(text: &str) -> bool {
    serde_json::from_str::<Value>(text)
        .ok()
        .and_then(|v| {
            v.get("msg")
                .or_else(|| v.get("message"))
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .is_some_and(|m| m.to_ascii_lowercase().contains("no active buddy"))
}

/// 构造「尚未领取 Buddy」错误文案（带 [`TRAVEL_NO_BUDDY_PREFIX`]，不含令牌失效字样）。
pub(super) fn no_buddy_error() -> String {
    format!(
        "{}尚未领取 Buddy（宠物），请先在 WorkBuddy 成长计划领取后再派出旅行",
        TRAVEL_NO_BUDDY_PREFIX
    )
}

/// `/activity/growth/buddy/info` 的 `data.buddy` 是否为非空对象（当前已有 Buddy）。
pub(super) fn has_active_buddy(info: &Value) -> bool {
    info.pointer("/data/buddy").is_some_and(|b| !b.is_null())
}

/// 从 `/v2/activity/growth/tasks` 响应里取 `first_buddy` 任务的 `accept_status`。
pub(super) fn first_buddy_task_status(tasks: &Value) -> Option<String> {
    tasks
        .pointer("/data/tasks")
        .and_then(Value::as_array)
        .and_then(|list| {
            list.iter()
                .find(|t| t.get("task_code").and_then(Value::as_str) == Some("first_buddy"))
        })
        .and_then(|t| t.get("accept_status").and_then(Value::as_str))
        .map(str::to_string)
}

/// 针对 `first_buddy` 任务状态的下一步动作。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FirstBuddyPlan {
    /// 任务已完成，可直接同意协议并领取首只 Buddy。
    Claim,
    /// 任务未接取：自动接取后需用户去 WorkBuddy 完成任务。
    AcceptAndWaitUser,
    /// 任务已接取未完成 / 已领取但无当前 Buddy：需用户完成或等待。
    WaitUser,
}

pub(super) fn plan_for_first_buddy(status: Option<&str>) -> FirstBuddyPlan {
    match status {
        Some("completed") => FirstBuddyPlan::Claim,
        Some("not_accepted") => FirstBuddyPlan::AcceptAndWaitUser,
        _ => FirstBuddyPlan::WaitUser,
    }
}

/// 从 `/activity/growth/buddy/first` 响应里取新 Buddy 的 `instance_id`。
pub(super) fn first_buddy_instance_id(first: &Value) -> Option<i64> {
    first
        .pointer("/data/buddy/instance/id")
        .and_then(Value::as_i64)
        .or_else(|| {
            first
                .pointer("/data/buddy/instance_id")
                .and_then(Value::as_i64)
        })
}

/// 自动检查/领取 Buddy 的结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuddyEnsureOutcome {
    /// 已有或已自动领取当前 Buddy，可以继续派出旅行。
    Ready,
    /// 尚未领取且需要用户先去 WorkBuddy 完成 `first_buddy` 任务（当日跳过旅行）。
    NeedsUserTask(String),
    /// 检查/领养过程失败（网络或服务端临时错误，下轮重试）。
    Failed(String),
}

fn ensure_growth_ok(body: &Value, action: &str) -> Result<(), String> {
    match body.get("code").and_then(Value::as_i64) {
        Some(0) => Ok(()),
        other => {
            let msg = body
                .get("msg")
                .or_else(|| body.get("message"))
                .and_then(Value::as_str)
                .unwrap_or_default();
            Err(format!("{} 失败 (code={:?}): {}", action, other, msg))
        }
    }
}

async fn growth_call(
    method: Method,
    path: &str,
    body: Option<Value>,
    access_token: &str,
    uid: Option<&str>,
    enterprise_id: Option<&str>,
    domain: Option<&str>,
) -> Result<Value, String> {
    let value =
        travel_request(method, path, body, access_token, uid, enterprise_id, domain).await?;
    ensure_growth_ok(&value, path)?;
    Ok(value)
}

/// 派出旅行前确保账号有当前 Buddy：没有时按官方 H5 流程自动领取首只 Buddy。
///
/// 只有 `first_buddy` 任务已 `completed` 才会自动同意协议（仅未同意时）并调用
/// `/activity/growth/buddy/first` + `/activity/growth/buddy/switch`；
/// 任务未完成时自动接取（`not_accepted` → `POST /activity/growth/tasks/accept`）
/// 并返回 [`BuddyEnsureOutcome::NeedsUserTask`]，由调度器当日跳过。
pub(crate) async fn ensure_buddy_for_travel(
    access_token: &str,
    uid: Option<&str>,
    enterprise_id: Option<&str>,
    domain: Option<&str>,
) -> BuddyEnsureOutcome {
    let info = match growth_call(
        Method::GET,
        "/activity/growth/buddy/info",
        None,
        access_token,
        uid,
        enterprise_id,
        domain,
    )
    .await
    {
        Ok(v) => v,
        Err(e) => return BuddyEnsureOutcome::Failed(e),
    };
    if has_active_buddy(&info) {
        return BuddyEnsureOutcome::Ready;
    }

    let tasks = match growth_call(
        Method::GET,
        "/v2/activity/growth/tasks",
        None,
        access_token,
        uid,
        enterprise_id,
        domain,
    )
    .await
    {
        Ok(v) => v,
        Err(e) => return BuddyEnsureOutcome::Failed(e),
    };

    match plan_for_first_buddy(first_buddy_task_status(&tasks).as_deref()) {
        FirstBuddyPlan::AcceptAndWaitUser => {
            let accepted = growth_call(
                Method::POST,
                "/activity/growth/tasks/accept",
                Some(json!({ "task_codes": ["first_buddy"] })),
                access_token,
                uid,
                enterprise_id,
                domain,
            )
            .await;
            let reason = if accepted.is_ok() {
                "尚未领取 Buddy（宠物）：已自动接取「领取一只 Buddy」任务，请在 WorkBuddy 新建任务并发起对话，完成后会自动领取并派出"
            } else {
                "尚未领取 Buddy（宠物）：请在 WorkBuddy 完成「领取一只 Buddy」任务（新建 1 个任务并发起对话），完成后会自动领取并派出"
            };
            return BuddyEnsureOutcome::NeedsUserTask(reason.to_string());
        }
        FirstBuddyPlan::WaitUser => {
            return BuddyEnsureOutcome::NeedsUserTask(
                "尚未领取 Buddy（宠物）：请先在 WorkBuddy 完成「领取一只 Buddy」任务（新建 1 个任务并发起对话），完成后会自动领取并派出"
                    .to_string(),
            );
        }
        FirstBuddyPlan::Claim => {}
    }

    // 官方 H5 在「同意并开启盲盒」时先同意协议；已同意则不重复提交。
    let agreement = match growth_call(
        Method::GET,
        "/activity/growth/buddy/agreement",
        None,
        access_token,
        uid,
        enterprise_id,
        domain,
    )
    .await
    {
        Ok(v) => v,
        Err(e) => return BuddyEnsureOutcome::Failed(e),
    };
    let agreed = agreement
        .pointer("/data/agreed")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if !agreed {
        if let Err(e) = growth_call(
            Method::POST,
            "/activity/growth/buddy/agreement",
            Some(json!({ "agree": true })),
            access_token,
            uid,
            enterprise_id,
            domain,
        )
        .await
        {
            return BuddyEnsureOutcome::Failed(format!("自动同意 Buddy 领取协议失败: {}", e));
        }
    }

    let first = match growth_call(
        Method::POST,
        "/activity/growth/buddy/first",
        None,
        access_token,
        uid,
        enterprise_id,
        domain,
    )
    .await
    {
        Ok(v) => v,
        Err(e) => return BuddyEnsureOutcome::Failed(format!("领取首只 Buddy 失败: {}", e)),
    };

    let Some(instance_id) = first_buddy_instance_id(&first) else {
        return BuddyEnsureOutcome::Failed("领取首只 Buddy 成功但响应缺少 instance id".to_string());
    };
    if let Err(e) = growth_call(
        Method::POST,
        "/activity/growth/buddy/switch",
        Some(json!({ "instance_id": instance_id })),
        access_token,
        uid,
        enterprise_id,
        domain,
    )
    .await
    {
        return BuddyEnsureOutcome::Failed(format!("设置当前 Buddy 失败: {}", e));
    }
    BuddyEnsureOutcome::Ready
}

#[cfg(test)]
mod tests {
    use super::super::travel::{travel_request_once, TravelAttempt, AUTH_EXPIRED_PREFIX};
    use super::*;
    use serde_json::json;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    async fn mock_status_response(status_line: &'static str, body: &'static str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("local addr");
        let server = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.expect("accept");
            let mut buf = vec![0u8; 8192];
            let _ = stream.read(&mut buf).await;
            let resp = format!(
                "HTTP/1.1 {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                status_line,
                body.len(),
                body
            );
            stream.write_all(resp.as_bytes()).await.expect("write");
        });
        let res = travel_request_once(
            &format!("http://{addr}"),
            5,
            reqwest::Method::POST,
            "/activity/growth/buddy/travel/depart",
            Some(json!({ "location_id": 1 })),
            "tok",
            Some("u1"),
            None,
            Some("www.workbuddy.cn"),
        )
        .await;
        server.await.expect("join server");
        match res {
            Err(TravelAttempt::Fatal(msg)) => msg,
            other => panic!("expected Fatal error, ok={}", other.is_ok()),
        }
    }

    #[test]
    fn no_buddy_body_is_detected_and_mapped_to_dedicated_error() {
        assert!(is_no_buddy_body(r#"{"code":403,"msg":"no active buddy"}"#));
        assert!(is_no_buddy_body(
            r#"{"code":403,"message":"No Active Buddy"}"#
        ));
        assert!(!is_no_buddy_body(r#"{"code":401,"msg":"unauthorized"}"#));
        assert!(!is_no_buddy_body("not json"));

        let err = no_buddy_error();
        assert!(err.starts_with(TRAVEL_NO_BUDDY_PREFIX));
        assert!(!err.starts_with(AUTH_EXPIRED_PREFIX));
    }

    #[tokio::test]
    async fn http_403_no_active_buddy_is_not_auth_expired() {
        let msg =
            mock_status_response("403 Forbidden", r#"{"code":403,"msg":"no active buddy"}"#).await;
        assert!(msg.starts_with(TRAVEL_NO_BUDDY_PREFIX), "msg={msg}");
        assert!(!msg.contains("令牌已失效"), "msg={msg}");
    }

    #[tokio::test]
    async fn http_401_still_reports_auth_expired() {
        let msg =
            mock_status_response("401 Unauthorized", r#"{"code":401,"msg":"unauthorized"}"#).await;
        assert!(msg.starts_with(AUTH_EXPIRED_PREFIX), "msg={msg}");
    }

    #[test]
    fn first_buddy_plan_and_task_parsing() {
        let tasks = json!({
            "code": 0,
            "data": {
                "tasks": [
                    { "task_code": "wb_finder_follow", "accept_status": "not_accepted" },
                    { "task_code": "first_buddy", "accept_status": "completed" }
                ]
            }
        });
        assert_eq!(
            first_buddy_task_status(&tasks).as_deref(),
            Some("completed")
        );
        assert_eq!(
            plan_for_first_buddy(Some("completed")),
            FirstBuddyPlan::Claim
        );
        assert_eq!(
            plan_for_first_buddy(Some("not_accepted")),
            FirstBuddyPlan::AcceptAndWaitUser
        );
        assert_eq!(
            plan_for_first_buddy(Some("accepted")),
            FirstBuddyPlan::WaitUser
        );
        assert_eq!(
            plan_for_first_buddy(Some("in_progress")),
            FirstBuddyPlan::WaitUser
        );
        assert_eq!(
            plan_for_first_buddy(Some("claimed")),
            FirstBuddyPlan::WaitUser
        );
        assert_eq!(plan_for_first_buddy(None), FirstBuddyPlan::WaitUser);
        assert_eq!(first_buddy_task_status(&json!({"data":{"tasks":[]}})), None);
    }

    #[test]
    fn buddy_presence_and_first_instance_id_parsing() {
        assert!(!has_active_buddy(&json!({"code":0,"data":{"buddy":null}})));
        assert!(has_active_buddy(
            &json!({"code":0,"data":{"buddy":{"instance_id":1}}})
        ));

        let first = json!({
            "code": 0,
            "data": {
                "already_claimed": false,
                "buddy": { "instance": { "id": 53633485, "current_buddy": 1 } }
            }
        });
        assert_eq!(first_buddy_instance_id(&first), Some(53633485));
        assert_eq!(first_buddy_instance_id(&json!({"data":{}})), None);
    }
}
