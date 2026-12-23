//! refresh responsibility.
use super::*;

/// 刷新节奏：**临期（<1 天）或「今天还没成功刷过」**才刷，其余情况复用现有 token。
///
/// 这是两个参考实现交汇出来的语义：
/// - WorkDaddy `scripts/token-refresh.js::shouldRefreshAccessToken`（阈值 `DAY_MS`）+ `daemon.js::refreshAccountBackupToken`
///   的 `dailyKeepalive`（当天没成功刷过就保活一次）；
/// - workbuddy2api-hub `wb_accounts.py::_refresh_locked` 给每个账号一把 `_refresh_lock`，注释明说
///   「上游会轮换 refresh token，并发刷新会让第二个用掉第一个已消费的串」。
///
/// 为什么不是"每轮全量刷"（我们原先的做法）：refresh token 的寿命只有 ~30 天
/// （`refreshExpiresIn≈2591662s`），access token 是 28 天 —— 不刷会把号"放死"，
/// 每轮全量刷又制造大量并发/重复刷新。每天一次保活 + 临期刷新是最小充分频率。
///
/// 为什么不是"只在临期刷"：那就把「refresh 已经坏了」藏起来（2026-10-17 起 refresh 就在失败，
/// 账号靠未过期 access token 撑到 10-23 才整片 401）。每日保活保证坏号 24h 内必然暴露。
///
/// 实测补充（2026-10-23，单账号）：先刷一次拿到新 `refreshToken`，再拿**旧串**连刷两次都是 200
/// ⇒ 至少对这个会话没有可观测的 reuse detection。但单点观测不足以推翻参考实现的并发告警，
/// 所以仍按保守策略走，并由 [`refresh_warning`] 把失败亮出来。
pub(super) const DAY_MS: i64 = 24 * 60 * 60 * 1000;

/// 上一次刷新成功的时间（毫秒），存在 `auth_raw.lastRefreshTime` 里（与客户端同名字段）。
pub(super) fn last_refresh_ms(account: &BuddyAccount) -> Option<i64> {
    account
        .auth_raw
        .as_ref()
        .and_then(|v| v.get("lastRefreshTime"))
        .and_then(|v| {
            v.as_i64()
                .or_else(|| v.as_str().and_then(|s| s.trim().parse::<i64>().ok()))
        })
        .map(|v| if v < 100_000_000_000 { v * 1000 } else { v })
}

pub(super) fn local_date_of(ms: i64) -> Option<chrono::NaiveDate> {
    chrono::Local
        .timestamp_millis_opt(ms)
        .single()
        .map(|dt| dt.date_naive())
}

/// 纯判定（便于单测）：`expires_at` / 上次刷新时间 / 当前时间。
///
/// 2026-12-05 修正：到期**未知**（`expiresAt=0`/缺失/老账号）时不再无条件返回 true ——
/// 那会让这类账号每次调用都刷一次令牌（面板每开一次、托盘每轮、任务前置各一次），
/// 反复轮换 refresh token 且把上游限流额度打满。未知到期改走「每日保活」判据：
/// 每天仍会刷一次，坏号 24h 内必然暴露；真过期由第二跳（用量 401 → 强制刷新）兜住。
pub(super) fn refresh_due_at(
    expires_at: Option<i64>,
    last_refresh_ms: Option<i64>,
    now_ms: i64,
) -> bool {
    let near_expiry = known_expiry_ms(expires_at).is_some_and(|ms| ms - now_ms < DAY_MS);
    if near_expiry {
        return true;
    }
    match last_refresh_ms {
        Some(ms) => local_date_of(ms) != local_date_of(now_ms),
        None => true,
    }
}
pub(super) fn token_refresh_due(account: &BuddyAccount, now_ms: i64) -> bool {
    refresh_due_at(account.expires_at, last_refresh_ms(account), now_ms)
}

pub(super) use super::refresh_concurrency::{refresh_transaction_lock, revoked_marker_can_clear};
pub(super) use super::refresh_merge::{payload_to_account, RefreshPayload};
/// 批量刷新/查询共用的吊销冷却判据（`usage_commands.rs` 也要用，故对外可见）。
pub use super::refresh_renewal::revoked_cooldown_active;
pub(super) use super::refresh_renewal::{
    apply_refresh_diagnostics, fetch_quota_side_channels, known_expiry_ms, quota_skip_reason,
    should_skip_quota_requests, token_known_expired,
};

/// 用现有账号刷新 token + 用量（参考 `refresh_payload_for_account_inner`）
/// 刷新只会改这四个字段，抽成小结构让「按节奏刷」和「401 后强制刷一次」共用同一段合并逻辑。
#[derive(Clone)]
pub(super) struct TokenState {
    pub(super) access: String,
    pub(super) refresh: Option<String>,
    pub(super) expires_at: Option<i64>,
    pub(super) domain: Option<String>,
}

impl TokenState {
    pub(super) fn from_account(account: &BuddyAccount) -> Self {
        Self {
            access: account.access_token.clone(),
            refresh: account.refresh_token.clone(),
            expires_at: account.expires_at,
            domain: account.domain.clone(),
        }
    }

    /// 把 refresh 响应合并进来（camelCase / snake_case 都认，缺字段就沿用原值）。
    pub(super) fn apply(&mut self, account: &BuddyAccount, data: &Value) {
        self.access = data
            .get("accessToken")
            .or_else(|| data.get("access_token"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| account.access_token.clone());
        self.refresh = data
            .get("refreshToken")
            .or_else(|| data.get("refresh_token"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .or_else(|| account.refresh_token.clone());
        self.expires_at = token_expiry_at(data).or(account.expires_at);
        self.domain = data
            .get("domain")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .or_else(|| account.domain.clone());
    }
}

pub(super) enum RefreshOutcome {
    Ok,
    /// 会话已被服务端吊销，刷新救不回来
    Revoked(String),
    /// 网络/其他原因，账号未必坏
    Failed(String),
}

/// 真正打 refresh 并把结果合进 `tokens`（调用方负责节奏与租约）。
pub(super) async fn do_refresh(
    platform: BuddyPlatform,
    account: &BuddyAccount,
    tokens: &mut TokenState,
) -> RefreshOutcome {
    let Some(refresh_tk) = account.refresh_token.as_deref() else {
        return RefreshOutcome::Failed("缺少 refresh token".to_string());
    };
    match refresh_token(
        platform,
        &tokens.access,
        refresh_tk,
        tokens.domain.as_deref(),
        account.uid.as_deref(),
    )
    .await
    {
        Ok(data) => {
            tokens.apply(account, &data);
            RefreshOutcome::Ok
        }
        Err(e) if e.starts_with(AUTH_REVOKED_PREFIX) => RefreshOutcome::Revoked(e),
        Err(e) => RefreshOutcome::Failed(e),
    }
}

pub async fn refresh_payload_for_account(
    platform: BuddyPlatform,
    account: &BuddyAccount,
) -> Result<(BuddyAccount, Option<String>), String> {
    // 账号级事务：整段「读账号 → 刷新 → 落盘」串行，避免并发刷新用掉已被消费的 refreshToken
    // 或用旧快照覆盖刚轮换的新 token（2026-12-05 修正，见 refresh_transaction_lock 注释）。
    let lease_key = account.uid.clone().unwrap_or_else(|| account.id.clone());
    let transaction = refresh_transaction_lock(&lease_key);
    let _transaction_guard = transaction.lock().await;

    // 锁内重读：等锁期间另一条路径可能已经轮换并落盘了新 token，
    // 继续用调用方快照里的旧 refreshToken 会命中 invalid_grant（把好号判死）。
    let account = match crate::commands::buddy::store::load_account(platform, &account.id) {
        Some(latest) if latest.refresh_token.is_some() => latest,
        _ => account.clone(),
    };
    let account = &account;

    let mut tokens = TokenState::from_account(account);
    // 服务端已吊销登录态（刷新也救不回来）时的原因，用于置账号状态与界面提示
    let mut auth_revoked: Option<String> = None;

    // 刷新失败但不属于"被吊销"时留个记录，配额也失败就一起报出来 ——
    // 否则 refresh 长期失败会被 eprintln 吞掉（2026-10-17~10-23 就是这么瞎了 6 天）。
    let mut refresh_warning: Option<String> = None;
    let now_ms = chrono::Utc::now().timestamp_millis();
    let mut refreshed_at: Option<i64> = None;

    // 第一跳：按节奏刷（临期 / 今天还没刷过）。手动点"刷新"也走这里 ——
    // 面板上的"刷新"刷新的是**用量数据**，令牌刷新与否由节奏决定，避免用户狂点把节奏打乱。
    if token_refresh_due(account, now_ms) {
        match do_refresh(platform, account, &mut tokens).await {
            RefreshOutcome::Ok => {
                // 刷新成功 ⇒ 之前的「已吊销」结论作废，账号恢复可用
                auth_revoked = None;
                refreshed_at = Some(now_ms);
            }
            RefreshOutcome::Revoked(e) => {
                eprintln!("[Buddy] 账号 {} 登录态已被服务端吊销: {}", account.id, e);
                auth_revoked = Some(e);
            }
            RefreshOutcome::Failed(e) => {
                eprintln!("[Buddy] Token 刷新失败，将使用现有 token 查询配额: {}", e);
                refresh_warning = Some(e);
            }
        }
    }

    // 死号不再白发 3 个积分请求：已判吊销、或已知过期且本轮没刷成功时，
    // dosage / payment / userResource 必然 401（2026-12-05 修正）。
    let skip_quota = should_skip_quota_requests(
        auth_revoked.is_some(),
        token_known_expired(account.expires_at, now_ms),
        refreshed_at.is_some(),
    );
    let (dosage, payment) = if skip_quota {
        (None, None)
    } else {
        fetch_quota_side_channels(
            platform,
            &tokens.access,
            account.uid.as_deref(),
            account.enterprise_id.as_deref(),
            tokens.domain.as_deref(),
        )
        .await
    };

    let mut quota_refresh_error: Option<String> = None;
    let fetch_quota = |tokens: &TokenState| {
        let access = tokens.access.clone();
        let domain = tokens.domain.clone();
        async move {
            fetch_quota_resource_for_account(
                platform,
                &access,
                account.uid.as_deref(),
                account.enterprise_id.as_deref(),
                domain.as_deref(),
            )
            .await
        }
    };
    let mut user_resource = if skip_quota {
        quota_refresh_error = Some(quota_skip_reason(
            auth_revoked.as_deref(),
            token_known_expired(account.expires_at, now_ms),
        ));
        None
    } else {
        match fetch_quota(&tokens).await {
            Ok(payload) => Some(payload),
            Err(err) => {
                eprintln!("[Buddy] 刷新 user_resource 失败: {}", err);
                if err.starts_with(AUTH_REVOKED_PREFIX) && auth_revoked.is_none() {
                    auth_revoked = Some(err.clone());
                }
                quota_refresh_error = Some(err);
                None
            }
        }
    };

    // 第二跳：用量接口判鉴权失败而本轮**还没刷过**令牌 → 强制刷一次再重试一次。
    // 这是"手动刷新"真正的意义所在：能救的号当场救回来，救不回来才判吊销。
    // 第一跳已经刷过还 401 ⇒ 刷新过的令牌照样被拒，直接认定吊销，不再浪费请求。
    // 本段已在账号级事务锁内，不需要再取非阻塞租约（取不到就跳过会让"能救的号"救不回来）。
    let quota_auth_failed = quota_refresh_error.as_deref().is_some_and(|err| {
        err.starts_with(AUTH_EXPIRED_PREFIX) || err.starts_with(AUTH_REVOKED_PREFIX)
    });
    if user_resource.is_none()
        && quota_auth_failed
        && refreshed_at.is_none()
        && account.refresh_token.is_some()
    {
        match do_refresh(platform, account, &mut tokens).await {
            RefreshOutcome::Ok => match fetch_quota(&tokens).await {
                Ok(payload) => {
                    user_resource = Some(payload);
                    quota_refresh_error = None;
                    auth_revoked = None;
                    refreshed_at = Some(now_ms);
                }
                Err(err) => {
                    eprintln!("[Buddy] 强制刷新后重试 user_resource 仍失败: {}", err);
                    quota_refresh_error = Some(err);
                }
            },
            RefreshOutcome::Revoked(e) => {
                eprintln!("[Buddy] 账号 {} 登录态已被服务端吊销: {}", account.id, e);
                auth_revoked = Some(e);
            }
            RefreshOutcome::Failed(e) => {
                eprintln!("[Buddy] 强制刷新失败: {}", e);
                refresh_warning = Some(e);
            }
        }
    }

    // 失败原因收口：配额失败 + 刷新也失败 = 账号真用不了，两个原因一起给，别只报"解析失败"
    if let Some(err) = quota_refresh_error.take() {
        let mut msg = err
            .strip_prefix(AUTH_REVOKED_PREFIX)
            .unwrap_or(&err)
            .to_string();
        if !err.starts_with(AUTH_REVOKED_PREFIX) {
            if let Some(warn) = &refresh_warning {
                msg = format!("{}（令牌刷新也失败：{}）", msg, warn);
            }
        }
        quota_refresh_error = Some(msg);
    }

    let dosage_data = dosage.as_ref().and_then(|v| v.get("data"));
    let dosage_notify_code = dosage_data
        .and_then(|d| d.get("dosageNotifyCode"))
        .map(|v| match v {
            Value::String(s) => s.clone(),
            Value::Number(n) => n.to_string(),
            _ => v.to_string(),
        });
    let dosage_notify_zh = dosage_data
        .and_then(|d| d.get("dosageNotifyZh"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());
    let dosage_notify_en = dosage_data
        .and_then(|d| d.get("dosageNotifyEn"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());

    let payment_data = payment.as_ref().and_then(|v| v.get("data"));
    let payment_type = payment_data
        .and_then(|d| {
            d.as_str().map(|s| s.to_string()).or_else(|| {
                d.get("paymentType")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
            })
        })
        .or_else(|| account.payment_type.clone());

    let mut combined_quota = account
        .quota_raw
        .as_ref()
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    if let Some(d) = &dosage {
        combined_quota.insert("dosage".to_string(), d.clone());
    }
    if let Some(p) = &payment {
        combined_quota.insert("payment".to_string(), p.clone());
    }
    if let Some(r) = &user_resource {
        combined_quota.insert("userResource".to_string(), r.clone());
    }

    let quota_raw = if combined_quota.is_empty() {
        account.quota_raw.clone()
    } else {
        Some(Value::Object(combined_quota))
    };

    let final_email =
        normalize_non_empty(Some(account.email.as_str())).unwrap_or_else(|| account.email.clone());

    // 登录态被吊销 → 落成账号状态，界面据此显示"需重新登录"、调度器据此跳过，
    // 而不是每次刷新都甩一个裸 401 让人以为是网络问题。
    //
    // **清除条件必须是「本轮真的成功过」**（2026-12-05 修正）：原实现只要本轮没观察到吊销
    // 就把 `auth_revoked` 清成 `normal`，包括网络故障 / 5xx / 租约没拿到这类"没看到"的情况。
    // 一次网络抖动就会抹掉有效的吊销标记，自动签到/旅行随即恢复并继续撞 401。
    // 对齐参考 D #490 的明确要求：「非 401 的临时失败不修改标记」。
    let observed_success =
        revoked_marker_can_clear(refreshed_at.is_some(), user_resource.is_some());
    let (status, status_reason) = match (&auth_revoked, account.status.as_deref()) {
        (Some(msg), _) => (
            Some(STATUS_AUTH_REVOKED.to_string()),
            Some(
                msg.strip_prefix(AUTH_REVOKED_PREFIX)
                    .unwrap_or(msg)
                    .to_string(),
            ),
        ),
        // 只有本轮确实成功过，才认定之前的吊销结论作废。
        (None, Some(prev)) if prev == STATUS_AUTH_REVOKED && observed_success => {
            (Some("normal".to_string()), None)
        }
        // 本轮没观察到吊销但也没成功（网络/5xx 等）→ 保留原标记，别误清。
        (None, _) => (account.status.clone(), account.status_reason.clone()),
    };

    let payload = RefreshPayload {
        email: final_email,
        uid: account.uid.clone(),
        nickname: account.nickname.clone(),
        enterprise_id: account.enterprise_id.clone(),
        enterprise_name: account.enterprise_name.clone(),
        access_token: tokens.access,
        refresh_token: tokens.refresh,
        token_type: account.token_type.clone(),
        expires_at: tokens.expires_at,
        domain: tokens.domain,
        plan_type: account.plan_type.clone(),
        dosage_notify_code,
        dosage_notify_zh,
        dosage_notify_en,
        payment_type,
        quota_raw,
        profile_raw: account.profile_raw.clone(),
        usage_raw: user_resource,
        status,
        status_reason,
    };

    let mut next = payload_to_account(platform, payload, Some(account));
    // 刷新成功记时间（每日保活判据）；**非吊销的刷新失败也要留痕** ——
    // 它此前只在配额也失败时被拼进错误文案，配额成功就彻底消失（2026-12-05 修正）。
    next.auth_raw = apply_refresh_diagnostics(
        next.auth_raw.take(),
        refreshed_at,
        refresh_warning.as_deref(),
        now_ms,
    );
    Ok((next, quota_refresh_error))
}

/// 用裸 token 构建账号（拉取资料 + 用量），参考 `build_payload_from_token`
pub async fn build_payload_from_token(
    platform: BuddyPlatform,
    access_token: &str,
) -> Result<BuddyAccount, String> {
    let client = build_client()?;
    let url = format!("{}{}/accounts", api_endpoint(platform), API_PREFIX);

    let resp = client
        .get(&url)
        .header(
            "User-Agent",
            request_headers::platform_chat_user_agent(platform, None),
        )
        .header("Authorization", format!("Bearer {}", access_token))
        .send()
        .await
        .map_err(|e| format!("请求 accounts 失败: {}", e))?;

    let body: Value = resp
        .json()
        .await
        .map_err(|e| format!("解析 accounts 响应失败: {}", e))?;

    let accounts = body
        .get("data")
        .and_then(|d| d.get("accounts"))
        .and_then(|a| a.as_array());

    let account_data = accounts
        .and_then(|arr| {
            arr.iter().find(|a| {
                a.get("lastLogin")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false)
            })
        })
        .or_else(|| accounts.and_then(|arr| arr.first()))
        .cloned()
        .unwrap_or(json!({}));

    let uid = account_data
        .get("uid")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let nickname = account_data
        .get("nickname")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let email = account_data
        .get("email")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let enterprise_id = account_data
        .get("enterpriseId")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());
    let enterprise_name = account_data
        .get("enterpriseName")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());

    let dosage = fetch_dosage_notify(
        platform,
        access_token,
        uid.as_deref(),
        enterprise_id.as_deref(),
        None,
    )
    .await
    .ok();
    let payment = fetch_payment_type(
        platform,
        access_token,
        uid.as_deref(),
        enterprise_id.as_deref(),
        None,
    )
    .await
    .ok();
    let user_resource = fetch_user_resource_with_access_token_default(
        platform,
        access_token,
        uid.as_deref(),
        enterprise_id.as_deref(),
        None,
    )
    .await
    .ok();

    let dosage_data = dosage.as_ref().and_then(|v| v.get("data"));
    let dosage_notify_code = dosage_data
        .and_then(|d| d.get("dosageNotifyCode"))
        .map(|v| match v {
            Value::String(s) => s.clone(),
            Value::Number(n) => n.to_string(),
            _ => v.to_string(),
        });
    let dosage_notify_zh = dosage_data
        .and_then(|d| d.get("dosageNotifyZh"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());
    let dosage_notify_en = dosage_data
        .and_then(|d| d.get("dosageNotifyEn"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());

    let payment_data = payment.as_ref().and_then(|v| v.get("data"));
    let payment_type = payment_data.and_then(|d| {
        d.as_str().map(|s| s.to_string()).or_else(|| {
            d.get("paymentType")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
        })
    });

    let mut combined_quota = serde_json::Map::new();
    if let Some(payload) = dosage.as_ref() {
        combined_quota.insert("dosage".to_string(), payload.clone());
    }
    if let Some(payload) = payment.as_ref() {
        combined_quota.insert("payment".to_string(), payload.clone());
    }
    if let Some(payload) = user_resource.as_ref() {
        combined_quota.insert("userResource".to_string(), payload.clone());
    }
    let quota_raw = if combined_quota.is_empty() {
        None
    } else {
        Some(Value::Object(combined_quota))
    };

    // uid / email 全空时不要落库：派生 id 只能退化成 `{platform}_user`，
    // 多个这种账号会互相覆盖，而且缺 uid 的账号上游根本用不了（X-User-Id）。
    if uid.is_none() && email.trim().is_empty() {
        return Err(
            "接口未返回账号信息（uid / email 均为空）：token 可能无效，或 /v2/plugin/accounts 契约变了"
                .to_string(),
        );
    }

    let email_final = if email.is_empty() {
        nickname
            .clone()
            .or_else(|| uid.clone())
            .unwrap_or_else(|| "unknown".to_string())
    } else {
        email
    };

    let now = chrono::Utc::now().timestamp();
    Ok(BuddyAccount {
        // id 由 store::upsert_account 按 uid/email 派生（{platform}_{md5}）
        id: String::new(),
        platform: platform.as_str().to_string(),
        email: email_final,
        uid,
        nickname,
        enterprise_id,
        enterprise_name,
        tags: None,
        access_token: access_token.to_string(),
        refresh_token: None,
        token_type: Some("Bearer".to_string()),
        expires_at: None,
        domain: None,
        plan_type: None,
        dosage_notify_code,
        dosage_notify_zh,
        dosage_notify_en,
        payment_type,
        quota_raw,
        usage_raw: user_resource,
        profile_raw: Some(account_data),
        status: Some("normal".to_string()),
        status_reason: None,
        quota_query_last_error: None,
        quota_query_last_error_at: None,
        usage_updated_at: Some(now),
        last_checkin_time: None,
        checkin_streak: 0,
        checkin_rewards: None,
        auth_raw: None,
        expiry_times: Default::default(),
        created_at: 0,
        last_used: 0,
    })
}
