//! CodeBuddy CLI 会话共享（junction 接管 + 归属收敛）的单元测试。
//!
//! 覆盖三件最容易出事的事：
//! 1. 受管 home 接管成 junction，且重复调用不破坏现场；
//! 2. 遗留真实目录并入用户家目录时**不覆盖**用户已有数据；
//! 3. 清理目录树时不跟随链接（否则会删光被接管目录里的数据）。
//!
//! 归属收敛与备份是纯文件/SQLite 操作，跨平台都能跑；
//! junction 依赖 `mklink /J`，只在 Windows 上跑。

use std::path::{Path, PathBuf};

use super::*;

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        let mut nonce = [0u8; 16];
        getrandom::getrandom(&mut nonce).unwrap();
        let suffix: String = nonce.iter().map(|byte| format!("{byte:02x}")).collect();
        let path = std::env::temp_dir().join(format!("kira-cli-sessions-{suffix}"));
        std::fs::create_dir_all(&path).expect("创建临时目录");
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        // 用自己的删除实现：目录里可能有 junction，普通 remove_dir_all 会跟着删。
        let _ = remove_tree_without_following_links(&self.0);
    }
}

/// 建一个带 `conversations` / `conversation_runtime_sources` 两张表的 catalog。
fn make_catalog(db_path: &Path, rows: &[(&str, &str)]) {
    let connection = rusqlite::Connection::open(db_path).expect("创建会话库");
    connection
        .execute_batch(
            "CREATE TABLE conversations (id TEXT PRIMARY KEY, user_id TEXT);\
             CREATE TABLE conversation_runtime_sources (id TEXT PRIMARY KEY, user_id TEXT);",
        )
        .expect("建表");
    for (id, uid) in rows {
        connection
            .execute(
                "INSERT INTO conversations (id, user_id) VALUES (?1, ?2)",
                rusqlite::params![id, uid],
            )
            .expect("写入会话");
    }
}

fn user_id_of(db_path: &Path, table: &str, id: &str) -> String {
    let connection = rusqlite::Connection::open(db_path).expect("打开会话库");
    connection
        .query_row(
            &format!("SELECT user_id FROM {table} WHERE id = ?1"),
            rusqlite::params![id],
            |row| row.get(0),
        )
        .expect("读取归属")
}

#[cfg(windows)]
#[test]
fn managed_home_becomes_a_junction_to_the_user_home() {
    let temp = TempDir::new();
    let managed = temp.path().join("managed");
    let user = temp.path().join("user");

    ensure_managed_home_at(&managed, &user).expect("接管受管目录");
    assert!(is_reparse_point(&managed), "受管 home 必须是重解析点");
    assert!(links_to(&managed, &user), "受管 home 必须指向用户家目录");
    // 会话正文零拷贝：受管路径下能直接看到用户家目录里的内容。
    std::fs::write(user.join("codebuddy.db"), b"db").unwrap();
    assert!(
        managed.join("codebuddy.db").exists(),
        "受管路径应看到用户家目录的数据"
    );
}

#[cfg(windows)]
#[test]
fn takeover_is_idempotent() {
    let temp = TempDir::new();
    let managed = temp.path().join("managed");
    let user = temp.path().join("user");

    ensure_managed_home_at(&managed, &user).expect("首次接管");
    ensure_managed_home_at(&managed, &user).expect("重复接管");
    ensure_managed_home_at(&managed, &user).expect("第三次接管");

    assert!(links_to(&managed, &user));
    assert!(user.is_dir(), "用户家目录必须还是真实目录");
}

#[cfg(windows)]
#[test]
fn legacy_managed_directory_is_merged_into_the_user_home() {
    let temp = TempDir::new();
    let managed = temp.path().join("managed");
    let user = temp.path().join("user");
    std::fs::create_dir_all(managed.join("projects")).unwrap();
    std::fs::write(managed.join("codebuddy.db"), b"legacy").unwrap();
    std::fs::write(managed.join("projects").join("a.jsonl"), b"{}").unwrap();

    ensure_managed_home_at(&managed, &user).expect("接管受管目录");

    assert_eq!(std::fs::read(user.join("codebuddy.db")).unwrap(), b"legacy");
    assert_eq!(
        std::fs::read(user.join("projects").join("a.jsonl")).unwrap(),
        b"{}"
    );
    assert!(links_to(&managed, &user));
}

#[cfg(windows)]
#[test]
fn merge_never_overwrites_the_user_home_files() {
    let temp = TempDir::new();
    let managed = temp.path().join("managed");
    let user = temp.path().join("user");
    std::fs::create_dir_all(&managed).unwrap();
    std::fs::create_dir_all(&user).unwrap();
    std::fs::write(managed.join("codebuddy.db"), b"legacy").unwrap();
    std::fs::write(user.join("codebuddy.db"), b"current").unwrap();

    ensure_managed_home_at(&managed, &user).expect("接管受管目录");

    assert_eq!(
        std::fs::read(user.join("codebuddy.db")).unwrap(),
        b"current",
        "用户家目录已有的文件不能被遗留目录覆盖"
    );
}

#[cfg(windows)]
#[test]
fn cleanup_never_follows_a_link_into_the_target() {
    let temp = TempDir::new();
    let outside = temp.path().join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("keep.txt"), b"keep").unwrap();

    let holder = temp.path().join("holder");
    std::fs::create_dir_all(&holder).unwrap();
    crate::commands::cache::create_junction(&holder.join("link"), &outside).expect("建 junction");

    remove_tree_without_following_links(&holder).expect("清理目录树");

    assert!(
        outside.join("keep.txt").exists(),
        "清理目录树不能删掉链接指向的内容"
    );
}

#[test]
fn remap_moves_conversation_rows_to_the_new_account() {
    let temp = TempDir::new();
    let db = temp.path().join("codebuddy.db");
    make_catalog(&db, &[("c1", "old-uid"), ("c2", "other-uid")]);

    let connection = rusqlite::Connection::open(&db).unwrap();
    connection
        .execute(
            "INSERT INTO conversation_runtime_sources (id, user_id) VALUES ('s1', 'old-uid')",
            [],
        )
        .unwrap();
    drop(connection);

    let changed = remap_catalog_user_id(&db, "old-uid", "new-uid").expect("收敛会话归属");
    assert_eq!(changed, 1, "只应改写属于旧账号的那一行");
    assert_eq!(user_id_of(&db, "conversations", "c1"), "new-uid");
    assert_eq!(user_id_of(&db, "conversations", "c2"), "other-uid");
    assert_eq!(
        user_id_of(&db, "conversation_runtime_sources", "s1"),
        "new-uid",
        "运行时来源表也要跟着收敛"
    );
}

#[test]
fn remap_is_skipped_when_nothing_would_change() {
    let temp = TempDir::new();
    let db = temp.path().join("codebuddy.db");
    make_catalog(&db, &[("c1", "uid-1")]);

    assert_eq!(remap_catalog_user_id(&db, "uid-1", "uid-1").unwrap(), 0);
    assert_eq!(remap_catalog_user_id(&db, "", "uid-2").unwrap(), 0);
    assert_eq!(remap_catalog_user_id(&db, "uid-1", "  ").unwrap(), 0);
    assert_eq!(
        remap_catalog_user_id(&temp.path().join("missing.db"), "uid-1", "uid-2").unwrap(),
        0,
        "库文件不存在时静默跳过"
    );
    assert_eq!(user_id_of(&db, "conversations", "c1"), "uid-1");
}

#[test]
fn backup_copies_the_catalog_only_once() {
    let temp = TempDir::new();
    let db = temp.path().join("codebuddy.db");
    std::fs::write(&db, b"catalog").unwrap();
    std::fs::write(temp.path().join("codebuddy.db-wal"), b"wal").unwrap();
    let marker = temp.path().join("state").join("catalog-backup.json");
    let backup_dir = temp.path().join("backups").join("catalog");

    let first = backup_catalog_once_at(&marker, &backup_dir, &db).expect("首次备份");
    assert!(first.is_some(), "首次必须留一份副本");
    let copied = std::fs::read_dir(&backup_dir).unwrap().count();
    assert_eq!(copied, 2, "主库与 wal 都该被备份");

    let second = backup_catalog_once_at(&marker, &backup_dir, &db).expect("再次备份");
    assert!(second.is_none(), "备份只做一次");
    assert_eq!(
        std::fs::read_dir(&backup_dir).unwrap().count(),
        2,
        "第二次不能再多出副本"
    );
    assert!(marker.exists(), "备份标记必须落盘");
}
