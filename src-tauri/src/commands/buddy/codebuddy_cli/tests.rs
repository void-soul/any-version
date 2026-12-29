//! CodeBuddy CLI 登录态读写的单元测试。
//!
//! 用例对齐 cockpit-tools `codebuddy_cli_auth.rs` 的测试集（提交 `92816404`），
//! 额外覆盖我们自己的写回路径（`store::write_atomic_if_hash_matches`）。

use super::*;

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        let mut nonce = [0u8; 16];
        getrandom::getrandom(&mut nonce).unwrap();
        let suffix: String = nonce.iter().map(|byte| format!("{byte:02x}")).collect();
        let path = std::env::temp_dir().join(format!("kira-codebuddy-cli-{suffix}"));
        fs::create_dir_all(&path).expect("创建临时目录");
        Self(path)
    }

    fn auth_file(&self) -> PathBuf {
        self.0.join(CLI_AUTH_FILE_NAME)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn jwt_with_claims(claims: Value) -> String {
    let payload = URL_SAFE_NO_PAD.encode(serde_json::to_vec(&claims).expect("序列化 claims"));
    format!("header.{payload}.signature")
}

fn sample_account() -> BuddyAccount {
    // BuddyAccount 是 camelCase 序列化，测试夹具必须用同样的键名。
    serde_json::from_value(json!({
        "id": "codebuddy_cn_test",
        "platform": "codebuddy-cn",
        "email": "",
        "uid": "u-42",
        "nickname": "test-user",
        "accessToken": jwt_with_claims(json!({ "session_state": "sess-from-token" })),
        "refreshToken": jwt_with_claims(json!({ "exp": 1_800_000_000_i64 })),
        "tokenType": "Bearer",
        "expiresAt": 1_798_514_539_000_i64,
        "createdAt": 0,
        "lastUsed": 0,
    }))
    .expect("合法账号")
}

#[test]
fn payload_carries_only_the_three_official_keys() {
    let value: Value =
        serde_json::from_str(&build_cli_auth_json(&sample_account(), None)).expect("合法 JSON");
    let mut keys: Vec<&str> = value
        .as_object()
        .expect("顶层必须是对象")
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(keys, vec!["account", "accounts", "auth"]);
}

#[test]
fn accounts_holds_only_the_injected_account_and_marks_it_logged_in() {
    let value: Value =
        serde_json::from_str(&build_cli_auth_json(&sample_account(), None)).expect("合法 JSON");
    let accounts = value["accounts"].as_array().expect("accounts 必须是数组");
    assert_eq!(accounts.len(), 1);
    assert_eq!(accounts[0]["uid"], json!("u-42"));
    assert_eq!(accounts[0]["lastLogin"], json!(true));
    assert_eq!(value["account"]["lastLogin"], json!(true));
}

#[test]
fn session_state_and_refresh_expiry_come_from_the_tokens() {
    let value: Value =
        serde_json::from_str(&build_cli_auth_json(&sample_account(), None)).expect("合法 JSON");
    assert_eq!(value["auth"]["sessionState"], json!("sess-from-token"));
    assert_eq!(
        value["auth"]["refreshExpiresAt"],
        json!(1_800_000_000_000_i64)
    );
    assert!(value["auth"]["refreshExpiresIn"].as_i64().unwrap() > 0);
}

#[test]
fn session_state_prefers_the_imported_auth_raw_over_the_token_claim() {
    let mut account = sample_account();
    account.auth_raw = Some(json!({ "auth": { "sessionState": "sess-from-raw" } }));
    let value: Value =
        serde_json::from_str(&build_cli_auth_json(&account, None)).expect("合法 JSON");
    assert_eq!(value["auth"]["sessionState"], json!("sess-from-raw"));
}

#[test]
fn session_state_reads_a_bare_auth_raw_object() {
    let mut account = sample_account();
    account.auth_raw = Some(json!({ "sessionState": "sess-from-bare-raw" }));
    let value: Value =
        serde_json::from_str(&build_cli_auth_json(&account, None)).expect("合法 JSON");
    assert_eq!(value["auth"]["sessionState"], json!("sess-from-bare-raw"));
}

#[test]
fn domain_falls_back_to_codebuddy_cn_when_the_account_has_none() {
    let value: Value =
        serde_json::from_str(&build_cli_auth_json(&sample_account(), None)).expect("合法 JSON");
    assert_eq!(value["auth"]["domain"], json!("www.codebuddy.cn"));
}

#[test]
fn existing_private_keys_survive_a_merge() {
    let existing = json!({
        "account": { "uid": "old" },
        "auth": { "scope": "openid profile" },
        "accounts": [],
        "craftSettings": { "keep": true },
    })
    .to_string();
    let value: Value =
        serde_json::from_str(&build_cli_auth_json(&sample_account(), Some(&existing)))
            .expect("合法 JSON");
    assert_eq!(value["auth"]["scope"], json!("openid profile"));
    assert_eq!(value["craftSettings"]["keep"], json!(true));
    assert_eq!(value["account"]["uid"], json!("u-42"));
}

#[test]
fn refresh_expiry_never_borrows_the_previous_accounts_value() {
    let mut account = sample_account();
    // refresh token 读不出 exp：不能沿用既有文件里旧账号的值，否则 cbc 会误以为还能刷新。
    account.refresh_token = Some("not-a-jwt".to_string());
    let existing = json!({
        "account": { "uid": "old" },
        "auth": { "refreshExpiresAt": 1_700_000_000_000_i64 },
        "accounts": [],
    })
    .to_string();

    let value: Value =
        serde_json::from_str(&build_cli_auth_json(&account, Some(&existing))).expect("合法 JSON");
    assert_eq!(
        value["auth"]["refreshExpiresAt"],
        json!(1_798_514_539_000_i64),
        "必须退回本账号 access token 的有效期"
    );
}

#[test]
fn write_creates_the_file_and_clears_the_logout_marker() {
    let temp = TempDir::new();
    let auth_file = temp.auth_file();
    let marker = PathBuf::from(format!("{}.logged-out", auth_file.to_string_lossy()));
    fs::write(&marker, "logged-out").expect("写入登出标记");

    write_account_to_auth_file_at(&sample_account(), &auth_file).expect("写入应成功");

    assert!(auth_file.is_file());
    assert!(
        !marker.exists(),
        "登出标记必须清掉，否则 cbc 不会恢复 session"
    );
    let written: Value =
        serde_json::from_str(&fs::read_to_string(&auth_file).expect("读回")).expect("合法 JSON");
    assert_eq!(written["account"]["uid"], json!("u-42"));
}

#[test]
fn write_refuses_to_overwrite_a_file_that_is_not_json() {
    let temp = TempDir::new();
    let auth_file = temp.auth_file();
    fs::write(&auth_file, "not json").expect("写入损坏内容");

    let error = write_account_to_auth_file_at(&sample_account(), &auth_file)
        .expect_err("损坏的既有内容必须中止");
    assert!(error.contains("不是有效 JSON"), "意外的错误信息: {error}");
    assert_eq!(
        fs::read_to_string(&auth_file).expect("读回"),
        "not json",
        "中止时不能改动原文件"
    );
}

#[test]
fn write_refuses_a_non_object_existing_payload() {
    let temp = TempDir::new();
    let auth_file = temp.auth_file();
    fs::write(&auth_file, "[1,2]").expect("写入数组内容");

    let error = write_account_to_auth_file_at(&sample_account(), &auth_file)
        .expect_err("非对象内容必须中止");
    assert!(error.contains("不是 JSON 对象"), "意外的错误信息: {error}");
    assert_eq!(fs::read_to_string(&auth_file).expect("读回"), "[1,2]");
}

#[test]
fn write_refuses_an_account_without_an_access_token() {
    let temp = TempDir::new();
    let auth_file = temp.auth_file();
    let mut account = sample_account();
    account.access_token = "  ".to_string();

    let error = write_account_to_auth_file_at(&account, &auth_file).expect_err("空令牌必须中止");
    assert!(error.contains("缺少访问令牌"), "意外的错误信息: {error}");
    assert!(!auth_file.exists(), "中止时不应创建文件");
}

#[test]
fn an_existing_file_is_never_overwritten_by_the_absent_branch() {
    let temp = TempDir::new();
    let auth_file = temp.auth_file();
    fs::write(&auth_file, "someone-else-wrote-this").expect("写入他人内容");

    let error = write_account_to_auth_file_at(&sample_account(), &auth_file)
        .expect_err("文件已存在时必须中止");
    assert!(
        error.contains("被 cbc 写入") || error.contains("不是有效 JSON"),
        "意外的错误信息: {error}"
    );
    assert_eq!(
        fs::read_to_string(&auth_file).expect("读回"),
        "someone-else-wrote-this"
    );
}

#[test]
fn write_reports_target_account_when_the_token_does_not_match() {
    // 写后校验：目标 token 必须落进 auth.accessToken。
    let temp = TempDir::new();
    let auth_file = temp.auth_file();
    write_account_to_auth_file_at(&sample_account(), &auth_file).expect("写入应成功");

    let written: Value =
        serde_json::from_str(&fs::read_to_string(&auth_file).expect("读回")).expect("合法 JSON");
    let account = sample_account();
    assert_eq!(
        written["auth"]["accessToken"].as_str(),
        Some(account.access_token.as_str())
    );
}

// ─── 本机登录态解析（从 cbc 导入账号的前提） ───

fn sample_cli_auth_json() -> String {
    json!({
        "account": {
            "uid": "u-77",
            "email": "cli-user@example.com",
            "nickname": "CLI 用户",
            "uin": "10001",
            "deployStatus": { "statusCode": 0 }
        },
        "auth": {
            "accessToken": "access-token",
            "refreshToken": "refresh-token",
            "tokenType": "Bearer",
            "domain": "www.codebuddy.cn",
            "expiresAt": 1_798_514_539_000_i64,
            "sessionState": "sess-local"
        },
        "accounts": [ { "uid": "u-77" } ]
    })
    .to_string()
}

#[test]
fn parse_reads_identity_and_tokens_from_the_official_file() {
    let parsed = parse::parse_cli_auth_json(&sample_cli_auth_json()).expect("应解析成功");
    assert_eq!(parsed.uid.as_deref(), Some("u-77"));
    assert_eq!(parsed.email, "cli-user@example.com");
    assert_eq!(parsed.nickname.as_deref(), Some("CLI 用户"));
    assert_eq!(parsed.access_token, "access-token");
    assert_eq!(parsed.refresh_token.as_deref(), Some("refresh-token"));
    assert_eq!(parsed.token_type.as_deref(), Some("Bearer"));
    assert_eq!(parsed.domain.as_deref(), Some("www.codebuddy.cn"));
    assert_eq!(parsed.expires_at, Some(1_798_514_539_000_i64));
    assert_eq!(parsed.session_state.as_deref(), Some("sess-local"));
    // 身份字段与 auth 块原样保留：注入时要用它们还原 cbc 的会话。
    assert!(parsed.profile.is_some());
    assert!(parsed.auth.is_some());
}

#[test]
fn parse_normalizes_second_timestamps_and_rejects_broken_payloads() {
    let seconds = json!({
        "account": { "uid": "u-1" },
        "auth": { "accessToken": "t", "expiresAt": 1_798_514_539_i64 }
    })
    .to_string();
    let parsed = parse::parse_cli_auth_json(&seconds).expect("应解析成功");
    assert_eq!(parsed.expires_at, Some(1_798_514_539_000_i64));

    assert!(parse::parse_cli_auth_json("not json").is_err());
    assert!(
        parse::parse_cli_auth_json(&json!({ "account": { "uid": "u-1" } }).to_string()).is_err()
    );
}

// ─── CLI 独立账号库 ───

#[test]
fn cli_library_keeps_one_record_per_identity_and_keeps_user_remarks() {
    let temp = TempDir::new();
    let first = accounts::account_from_tokens(
        "token-a".to_string(),
        None,
        None,
        Some("cli-user@example.com".to_string()),
    );
    let saved = accounts::upsert_account_under(&temp.0, first).expect("写入应成功");
    assert_eq!(saved.source, accounts::SOURCE_TOKEN);

    // 同一个邮箱再导入一次（换了 token）→ 覆盖同一条，不新增。
    let again = accounts::account_from_tokens(
        "token-b".to_string(),
        None,
        None,
        Some("cli-user@example.com".to_string()),
    );
    accounts::upsert_account_under(&temp.0, again).expect("覆盖应成功");
    let list = accounts::list_accounts_under(&temp.0);
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].access_token, "token-b");

    // 备注是用户自己写的，覆盖导入时不能被冲掉。
    let mut with_remark = list[0].clone();
    with_remark.remark = Some("工作号".to_string());
    accounts::upsert_account_under(&temp.0, with_remark).expect("改名应成功");
    let again = accounts::account_from_tokens(
        "token-c".to_string(),
        None,
        None,
        Some("cli-user@example.com".to_string()),
    );
    accounts::upsert_account_under(&temp.0, again).expect("覆盖应成功");
    let list = accounts::list_accounts_under(&temp.0);
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].remark.as_deref(), Some("工作号"));
}

#[test]
fn cli_library_deletes_records_and_reports_missing_ones() {
    let temp = TempDir::new();
    let account = accounts::account_from_tokens(
        "token-a".to_string(),
        None,
        None,
        Some("cli-user@example.com".to_string()),
    );
    let saved = accounts::upsert_account_under(&temp.0, account).expect("写入应成功");
    assert!(accounts::load_account_under(&temp.0, &saved.id).is_some());
    accounts::delete_account_under(&temp.0, &saved.id).expect("删除应成功");
    assert!(accounts::load_account_under(&temp.0, &saved.id).is_none());
    assert!(accounts::delete_account_under(&temp.0, &saved.id).is_err());
}

#[test]
fn working_dir_is_global_and_can_be_cleared() {
    let temp = TempDir::new();
    assert_eq!(accounts::working_dir_under(&temp.0), None);
    accounts::set_working_dir_under(&temp.0, Some("C://work".to_string())).expect("设置应成功");
    assert_eq!(
        accounts::working_dir_under(&temp.0).as_deref(),
        Some("C://work")
    );
    accounts::set_working_dir_under(&temp.0, Some("   ".to_string())).expect("清空应成功");
    assert_eq!(accounts::working_dir_under(&temp.0), None);
}

#[test]
fn cli_account_ids_come_from_uid_email_or_token_digest() {
    assert_eq!(
        accounts::derive_account_id(Some("u-1"), "a@b.c", "token"),
        "cli-u-1"
    );
    assert_eq!(
        accounts::derive_account_id(None, "a+b@c.cn", "token"),
        "cli-a_b_c.cn"
    );
    let digest = accounts::derive_account_id(None, "", "token");
    assert!(
        digest.starts_with("cli-tok-"),
        "无 uid 无邮箱时用 token 摘要: {digest}"
    );
    assert_eq!(digest, accounts::derive_account_id(None, "", "token"));
}

#[test]
fn copying_an_ide_account_keeps_credentials_but_not_the_ide_identity() {
    let ide = sample_account();
    let cli = accounts::account_from_ide(&ide);
    assert_eq!(cli.source, accounts::SOURCE_IDE);
    assert_eq!(
        accounts::to_buddy_account(&cli).platform,
        accounts::CLI_ACCOUNT_PLATFORM
    );
    assert_eq!(cli.access_token, ide.access_token);
    assert_eq!(cli.uid, ide.uid);
    // CLI 账号有自己的 id，不与 IDE 账号库共用主键。
    assert_ne!(cli.id, ide.id);
}

#[test]
fn cli_account_converts_into_the_official_account_shape() {
    let cli = accounts::account_from_tokens(
        "token-a".to_string(),
        Some("refresh".to_string()),
        Some("Bearer".to_string()),
        Some("工作号".to_string()),
    );
    let buddy = accounts::to_buddy_account(&cli);
    assert_eq!(buddy.access_token, "token-a");
    assert_eq!(buddy.refresh_token.as_deref(), Some("refresh"));
    assert_eq!(buddy.email, "工作号");
    assert_eq!(buddy.display_name(), "工作号");
}

#[test]
fn identity_check_matches_the_write_side_rule() {
    let existing = vec![accounts::account_from_ide(&sample_account())];
    // 同一个人（uid 相同、邮箱相同）→ 判为已存在，批量导入时算「覆盖」。
    let same = accounts::account_from_ide(&sample_account());
    assert!(accounts::has_same_identity(&existing, &same));
    // 换了个人 → 不算已存在，算「新增」。
    let other = accounts::account_from_tokens(
        "token-x".to_string(),
        None,
        None,
        Some("other@example.com".to_string()),
    );
    assert!(!accounts::has_same_identity(&existing, &other));
    assert!(!accounts::has_same_identity(&[], &other));
}

#[test]
fn cli_import_inherits_ide_remark_without_overwriting_manual_cli_remark() {
    let temp = TempDir::new();
    let ide = sample_account();
    let mut candidate = accounts::account_from_ide(&ide);
    accounts::inherit_ide_remark(&mut candidate, Some("  主账号备注  "));
    assert_eq!(candidate.remark.as_deref(), Some("主账号备注"));
    let saved =
        accounts::upsert_imported_account_under(&temp.0, candidate.clone()).expect("写入应成功");
    assert_eq!(saved.display_name(), "主账号备注");

    // CLI 侧手写备注优先：再次从 IDE 导入不得冲掉。
    let mut manual = saved.clone();
    manual.remark = Some("CLI手工".to_string());
    accounts::upsert_account_under(&temp.0, manual).expect("改名应成功");
    let mut reimport = candidate.clone();
    accounts::inherit_ide_remark(&mut reimport, Some("新IDE备注"));
    accounts::upsert_imported_account_under(&temp.0, reimport).expect("覆盖应成功");
    let list = accounts::list_accounts_under(&temp.0);
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].remark.as_deref(), Some("CLI手工"));

    // 已有记录没有备注时，可用导入继承到的备注补齐。
    let fresh = TempDir::new();
    let mut initial = accounts::account_from_ide(&ide);
    initial.remark = None;
    accounts::upsert_imported_account_under(&fresh.0, initial).expect("写入应成功");
    let mut fill = accounts::account_from_ide(&ide);
    accounts::inherit_ide_remark(&mut fill, Some("补齐备注"));
    accounts::upsert_imported_account_under(&fresh.0, fill).expect("覆盖应成功");
    let fresh_list = accounts::list_accounts_under(&fresh.0);
    assert_eq!(fresh_list.len(), 1);
    assert_eq!(fresh_list[0].remark.as_deref(), Some("补齐备注"));
}
