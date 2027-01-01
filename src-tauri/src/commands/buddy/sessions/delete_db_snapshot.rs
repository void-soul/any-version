//! 删除会话前的数据库快照（对齐 WorkDaddy `scripts/session-db.js::backupBeforeDelete`）。
//!
//! 参考侧语义（`daemon.js:13015-13049`）：
//! - 只在**本批命中会话数 > 0** 时备份；
//! - 备份在**任何文件 / 规则 / DB 行删除之前**完成；
//! - **备份失败 = 阻断删除**（409，等用户显式放行）—— fail-closed；
//! - 快照只含数据库记录（`PRAGMA journal_mode=DELETE` 固化成无 WAL 的独立库）；
//! - 目录 `<DATA_DIR>/session-delete-backups/<label>/`，文件 `0600`、目录 `0700`；
//! - **保留 3 份**（当前 + 历史 2），只轮转受管文件名，不碰目录里的其它文件；
//! - 旧快照轮转失败只记日志，不阻断（参考侧 `rotationFailed`）。
//!
//! 我们此前**完全没有这一步**：正文与 DB 行是真删，删错了没有任何回滚依据。
//!
//! 抽成独立文件的原因：`sessions/workbuddy_deletion.rs` 与 `sessions/deletion.rs` 都要用，
//! 且新语义必须可单测（AUDIT-049：新文件必须 < 500 行）。

use std::path::{Path, PathBuf};

/// 保留的快照份数（当前 + 历史 2）。
pub(super) const SNAPSHOT_KEEP: usize = 3;

/// 快照目录名（相对数据根）。
const SNAPSHOT_DIR: &str = "session-delete-backups";

/// 受管快照文件名：`<label>-<UTC stamp>-<count>-sessions-<32 位 hex>.db`。
///
/// stamp 形如 `20261205T021030123Z`（字典序 == 时间序，轮转直接按名字排序）。
pub(super) fn snapshot_file_name(label: &str, count: usize) -> String {
    let stamp = chrono::Utc::now().format("%Y%m%dT%H%M%S%3fZ");
    let mut uuid = [0u8; 16];
    let _ = getrandom::getrandom(&mut uuid);
    let uuid: String = uuid.iter().map(|b| format!("{:02x}", b)).collect();
    format!("{}-{}-{}-sessions-{}.db", label, stamp, count, uuid)
}

/// 是否受管快照文件（只轮转这些，绝不碰目录里的其它文件）。
pub(super) fn is_managed_snapshot(label: &str, name: &str) -> bool {
    let Some(rest) = name.strip_prefix(&format!("{}-", label)) else {
        return false;
    };
    let Some(rest) = rest.strip_suffix(".db") else {
        return false;
    };
    let parts: Vec<&str> = rest.split('-').collect();
    let [stamp, count, kind, uuid] = parts.as_slice() else {
        return false;
    };
    let stamp_ok = stamp.len() == 19
        && stamp.ends_with('Z')
        && stamp.as_bytes()[8] == b'T'
        && stamp[..8].chars().all(|c| c.is_ascii_digit())
        && stamp[9..18].chars().all(|c| c.is_ascii_digit());
    stamp_ok
        && !count.is_empty()
        && count.chars().all(|c| c.is_ascii_digit())
        && *kind == "sessions"
        && uuid.len() == 32
        && uuid.chars().all(|c| c.is_ascii_hexdigit())
}

/// 快照目录：`<data_root>/session-delete-backups/<label>/`。
pub(super) fn snapshot_dir(data_root: &Path, label: &str) -> PathBuf {
    data_root.join(SNAPSHOT_DIR).join(label)
}

/// 轮转：只保留最新 [`SNAPSHOT_KEEP`] 份受管快照。
///
/// 返回被清理掉的份数；清理失败由调用方决定是否阻断（参考侧：只记日志）。
pub(super) fn rotate_snapshots(dir: &Path, label: &str) -> Result<usize, String> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("读取快照目录失败: {}", e))?;
    let mut managed: Vec<String> = entries
        .flatten()
        .filter(|entry| entry.file_type().map(|t| t.is_file()).unwrap_or(false))
        .map(|entry| entry.file_name().to_string_lossy().to_string())
        .filter(|name| is_managed_snapshot(label, name))
        .collect();
    // 名字里的 stamp 是定长 UTC 时间戳：字典序倒序 == 时间倒序
    managed.sort();
    managed.reverse();
    let mut removed = 0usize;
    for name in managed.into_iter().skip(SNAPSHOT_KEEP) {
        std::fs::remove_file(dir.join(&name))
            .map_err(|e| format!("清理旧快照失败 {}: {}", name, e))?;
        removed += 1;
    }
    Ok(removed)
}

/// 在删除任何正文 / DB 行之前给会话库做快照。
///
/// **失败必须由调用方当作"中止删除"处理**（fail-closed）：此时正文与 DB 行都还没动，
/// 用户修好（磁盘满 / 库被占用）后重试即可，不会丢数据。
///
/// `count` 是本批要删的会话条数（进文件名，排查时能看出那次删了多少）。
pub(super) fn backup_before_delete(
    db_path: &Path,
    data_root: &Path,
    label: &str,
    count: usize,
) -> Result<PathBuf, String> {
    if count == 0 {
        return Err("本批没有命中任何会话，无需快照".to_string());
    }
    // 源库必须是普通文件：符号链接 / 目录一律拒绝（参考侧逐段 lstat 校验）
    let metadata = std::fs::symlink_metadata(db_path)
        .map_err(|e| format!("读取会话数据库属性失败 {}: {}", db_path.display(), e))?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(format!(
            "会话数据库不是普通文件，拒绝快照: {}",
            db_path.display()
        ));
    }

    let dir = snapshot_dir(data_root, label);
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("创建快照目录失败 {}: {}", dir.display(), e))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
    }

    let final_path = dir.join(snapshot_file_name(label, count));
    // staging：先写到临时名再原子 rename，失败不留半成品
    let staging = dir.join(format!(
        ".pending-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let result = (|| -> Result<(), String> {
        let connection = rusqlite::Connection::open_with_flags(
            db_path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .map_err(|e| format!("打开会话数据库失败 {}: {}", db_path.display(), e))?;
        connection
            .busy_timeout(std::time::Duration::from_secs(5))
            .map_err(|e| format!("设置会话数据库超时失败: {}", e))?;
        // VACUUM INTO 生成**独立**库（不带 -wal/-shm 副文件），与参考侧 journal_mode=DELETE 等价
        let escaped = staging.to_string_lossy().replace('\'', "''");
        connection
            .execute_batch(&format!("VACUUM INTO '{}';", escaped))
            .map_err(|e| format!("生成会话数据库快照失败: {}", e))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&staging, std::fs::Permissions::from_mode(0o600))
                .map_err(|e| format!("设置快照权限失败: {}", e))?;
        }
        std::fs::rename(&staging, &final_path)
            .map_err(|e| format!("提交快照失败 {}: {}", final_path.display(), e))?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&staging);
        return result.map(|_| final_path);
    }
    // 轮转失败只记日志：快照本身已经落盘，删除可以继续（参考侧 rotationFailed）
    if let Err(error) = rotate_snapshots(&dir, label) {
        eprintln!(
            "[Buddy Sessions] 会话数据库已备份，但旧快照清理失败: {}",
            error
        );
    }
    Ok(final_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "kira-snapshot-{}-{}-{}",
            tag,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn managed_snapshot_names_are_strictly_matched() {
        let good = "workbuddy-20261205T021030123Z-3-sessions-0123456789abcdef0123456789abcdef.db";
        assert!(is_managed_snapshot("workbuddy", good));
        // 其它 label / 非受管文件 / 手工备份都不能被轮转删掉
        assert!(!is_managed_snapshot("codebuddy-cn", good));
        assert!(!is_managed_snapshot("workbuddy", "manual.db"));
        assert!(!is_managed_snapshot("workbuddy", "workbuddy-notes.txt"));
        assert!(!is_managed_snapshot(
            "workbuddy",
            "workbuddy-20261205T021030123Z-x-sessions-0123456789abcdef0123456789abcdef.db"
        ));
        assert!(!is_managed_snapshot(
            "workbuddy",
            "workbuddy-20261205T021030123Z-3-sessions-short.db"
        ));
        // 自己生成的名字必须受管（否则永远轮转不掉）
        let generated = snapshot_file_name("workbuddy", 7);
        assert!(
            is_managed_snapshot("workbuddy", &generated),
            "{}",
            generated
        );
    }

    #[test]
    fn rotation_keeps_three_newest_and_never_touches_foreign_files() {
        let dir = temp_dir("rotate");
        for stamp in [
            "20261201T000000000Z",
            "20261202T000000000Z",
            "20261203T000000000Z",
            "20261204T000000000Z",
            "20261205T000000000Z",
        ] {
            let name = format!(
                "workbuddy-{}-1-sessions-0123456789abcdef0123456789abcdef.db",
                stamp
            );
            std::fs::write(dir.join(name), b"x").unwrap();
        }
        std::fs::write(dir.join("manual.db"), b"keep").unwrap();

        let removed = rotate_snapshots(&dir, "workbuddy").unwrap();
        assert_eq!(removed, 2);
        let mut names: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        names.sort();
        assert_eq!(
            names,
            vec![
                "manual.db".to_string(),
                "workbuddy-20261203T000000000Z-1-sessions-0123456789abcdef0123456789abcdef.db"
                    .to_string(),
                "workbuddy-20261204T000000000Z-1-sessions-0123456789abcdef0123456789abcdef.db"
                    .to_string(),
                "workbuddy-20261205T000000000Z-1-sessions-0123456789abcdef0123456789abcdef.db"
                    .to_string(),
            ]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn snapshot_is_a_standalone_readable_copy() {
        let root = temp_dir("backup");
        let db_path = root.join("workbuddy.db");
        {
            let conn = rusqlite::Connection::open(&db_path).unwrap();
            conn.execute_batch(
                "CREATE TABLE sessions (id TEXT PRIMARY KEY, title TEXT);
                 INSERT INTO sessions (id, title) VALUES ('a', 'first'), ('b', 'second');",
            )
            .unwrap();
        }
        let snapshot = backup_before_delete(&db_path, &root, "workbuddy", 2).unwrap();
        assert!(snapshot.is_file());
        assert!(is_managed_snapshot(
            "workbuddy",
            &snapshot.file_name().unwrap().to_string_lossy()
        ));
        // 快照是独立库：能只读打开并读到删除前的全部行
        let conn = rusqlite::Connection::open_with_flags(
            &snapshot,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .unwrap();
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM sessions", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 2);
        // 不产生 -wal 副文件（VACUUM INTO 的独立库）
        assert!(!snapshot.with_extension("db-wal").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn snapshot_refuses_symlinked_or_missing_sources() {
        let root = temp_dir("refuse");
        // 不存在
        assert!(backup_before_delete(&root.join("missing.db"), &root, "workbuddy", 1).is_err());
        // 空批次不需要快照
        let db_path = root.join("workbuddy.db");
        std::fs::write(&db_path, b"not-a-db").unwrap();
        assert!(backup_before_delete(&db_path, &root, "workbuddy", 0).is_err());
        // 符号链接源库必须拒绝（否则可能把链接指向的任意文件复制出去）
        #[cfg(unix)]
        {
            let link = root.join("linked.db");
            std::os::unix::fs::symlink(&db_path, &link).unwrap();
            let error = backup_before_delete(&link, &root, "workbuddy", 1).unwrap_err();
            assert!(error.contains("普通文件"), "{}", error);
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn repeated_backups_are_rotated_to_three() {
        let root = temp_dir("repeat");
        let db_path = root.join("workbuddy.db");
        {
            let conn = rusqlite::Connection::open(&db_path).unwrap();
            conn.execute_batch("CREATE TABLE sessions (id TEXT PRIMARY KEY);")
                .unwrap();
        }
        for count in 1..=5 {
            backup_before_delete(&db_path, &root, "workbuddy", count).unwrap();
        }
        let dir = snapshot_dir(&root, "workbuddy");
        let managed = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|name| is_managed_snapshot("workbuddy", name))
            .count();
        assert_eq!(managed, SNAPSHOT_KEEP);
        let _ = std::fs::remove_dir_all(&root);
    }
}
