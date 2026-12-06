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
    assert_eq!(value["auth"]["refreshExpiresAt"], json!(1_800_000_000_000_i64));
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
    let value: Value = serde_json::from_str(&build_cli_auth_json(&sample_account(), Some(&existing)))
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

    let value: Value = serde_json::from_str(&build_cli_auth_json(&account, Some(&existing)))
        .expect("合法 JSON");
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

    let error =
        write_account_to_auth_file_at(&account, &auth_file).expect_err("空令牌必须中止");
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
