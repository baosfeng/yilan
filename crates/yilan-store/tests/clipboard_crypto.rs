//! G9-B 静态加密取证测试：真实文件字节扫描、错口令拒绝、重启 / 锁定 / 关加密 / 改口令 / 备份回退。

use std::fs;
use std::path::{Path, PathBuf};
#[cfg(unix)]
use std::process::Command;

use yilan_core::clipboard::{ClipDraft, ClipKind};
use yilan_store::cipher;
use yilan_store::lock::PasscodeStore;
use yilan_store::Store;

const MARKER: &str = "SUPER-SECRET-CLIPBOARD-TEXT-9f3a71";
const RTF_MARKER: &str = "RTF-SECRET-FRAGMENT-77aa";
const HTML_MARKER: &str = "HTML-SECRET-FRAGMENT-88bb";

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("yilan-crypto-{tag}-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn draft() -> ClipDraft {
    ClipDraft {
        kind: ClipKind::Text,
        text: Some(format!("{MARKER}\n第二行中文内容")),
        preview: MARKER.to_string(),
        image_file: None,
        image_width: None,
        image_height: None,
        content_hash: "hash-secret".to_string(),
        source_bundle_id: Some("com.apple.Terminal".to_string()),
        source_app_name: Some("Terminal".to_string()),
        truncated: false,
        rtf: Some(format!("{{\\rtf1 {RTF_MARKER}}}")),
        html: Some(format!("<b>{HTML_MARKER}</b>")),
        rtf_dropped: false,
    }
}

fn passcode_fixture(dir: &Path, passcode: &str) -> yilan_store::lock::ClipKey {
    let lock = PasscodeStore::with_iterations(dir.join("clipboard-lock.json"), 100);
    lock.set(passcode).unwrap();
    lock.unlock(passcode).unwrap().expect("口令可解锁")
}

/// 扫描 db / -wal / -shm 的原始字节：明文标记一个都不能出现。
fn assert_no_plaintext_in_db_files(dir: &Path, markers: &[&str]) {
    for name in ["clipboard.db", "clipboard.db-wal", "clipboard.db-shm"] {
        let path = dir.join(name);
        let Ok(bytes) = fs::read(&path) else {
            continue;
        };
        for marker in markers {
            assert!(
                !bytes
                    .windows(marker.len())
                    .any(|window| window == marker.as_bytes()),
                "{name} 里出现了明文 {marker}"
            );
        }
    }
    #[cfg(unix)]
    {
        let db = dir.join("clipboard.db");
        // 真实取证：系统 strings 也读不到。
        if let Ok(output) = Command::new("strings").arg(&db).output() {
            let text = String::from_utf8_lossy(&output.stdout);
            for marker in markers {
                assert!(!text.contains(marker), "strings 读到了 {marker}");
            }
        }
    }
}

fn seeded_store(dir: &Path) -> Store {
    let store = Store::open(&dir.join("clipboard.db")).unwrap();
    store.upsert(&draft(), 1.0).unwrap();
    store
}

#[test]
fn encrypt_hides_text_and_survives_restart_lock_and_wrong_key() {
    let dir = temp_dir("roundtrip");
    let key = passcode_fixture(&dir, "correct horse battery");
    let store = seeded_store(&dir);
    let backup = store.rewrap(Some(key.db())).unwrap();

    // 迁移前自动明文备份：旧库完整可读，路径返回给调用方。
    assert!(backup.is_file());
    assert!(backup.to_string_lossy().contains("pre-encrypt"));
    let backup_bytes = fs::read(&backup).unwrap();
    assert!(cipher::has_sqlite_header(&backup_bytes));
    assert!(backup_bytes
        .windows(MARKER.len())
        .any(|window| window == MARKER.as_bytes()));

    // 现库是密文，db / wal / shm 与 strings 都搜不到正文、RTF、HTML。
    assert!(cipher::is_encrypted_db(&dir.join("clipboard.db")));
    assert_no_plaintext_in_db_files(&dir, &[MARKER, RTF_MARKER, HTML_MARKER]);
    // 当前连接仍可读（无需重开）。
    assert_eq!(
        store.get_by_hash("hash-secret").unwrap().unwrap().text,
        Some(format!("{MARKER}\n第二行中文内容"))
    );
    drop(store);

    // 重启：明文 Store::open 拒绝；错 key 拒绝且不破坏文件；正 key 可读。
    assert!(Store::open(&dir.join("clipboard.db")).is_err());
    let before = fs::read(dir.join("clipboard.db")).unwrap();
    assert!(Store::open_encrypted(&dir.join("clipboard.db"), &[0u8; 32]).is_err());
    assert_eq!(fs::read(dir.join("clipboard.db")).unwrap(), before);
    let locked = Store::open_locked(&dir.join("clipboard.db"));
    assert!(!locked.is_open());
    assert!(locked.get_by_hash("hash-secret").is_err());
    locked.unlock_with_key(&[0u8; 32]).unwrap_err();
    assert!(!locked.is_open());
    locked.unlock_with_key(key.db()).unwrap();
    assert!(locked.is_open());
    assert!(locked.get_by_hash("hash-secret").unwrap().is_some());
    // 锁定丢弃连接与 key：之后读失败；再次解锁可读。
    locked.close();
    assert!(!locked.is_open());
    assert!(locked.get_by_hash("hash-secret").is_err());
    locked.unlock_with_key(key.db()).unwrap();
    assert!(locked.get_by_hash("hash-secret").unwrap().is_some());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn decrypt_to_plaintext_and_rekey_with_old_key_readable() {
    let dir = temp_dir("rekey");
    let key1 = passcode_fixture(&dir, "first passcode");
    let store = seeded_store(&dir);
    let enc_backup = store.rewrap(Some(key1.db())).unwrap();
    assert!(enc_backup.to_string_lossy().contains("pre-encrypt"));

    // 改口令 → 新 key 重封装；旧 key 的备份仍可读，新库旧 key 打不开。
    let lock = PasscodeStore::with_iterations(dir.join("clipboard-lock.json"), 100);
    lock.set("second passcode").unwrap();
    let key2 = lock.unlock("second passcode").unwrap().unwrap();
    assert_ne!(key1.db(), key2.db());
    let rekey_backup = store.rewrap(Some(key2.db())).unwrap();
    assert!(rekey_backup.to_string_lossy().contains("pre-rekey"));
    assert!(Store::open_encrypted(&dir.join("clipboard.db"), key1.db()).is_err());
    assert_no_plaintext_in_db_files(&dir, &[MARKER, RTF_MARKER, HTML_MARKER]);
    drop(store);
    let old = Store::open_encrypted(&rekey_backup, key1.db()).unwrap();
    assert!(old.get_by_hash("hash-secret").unwrap().is_some());
    let now = Store::open_encrypted(&dir.join("clipboard.db"), key2.db()).unwrap();
    assert_eq!(now.count().unwrap(), 1);

    // 清除口令 → 解密回明文库；旧库（密文）备份保留且需旧 key 才能读。
    let dec_backup = now.rewrap(None).unwrap();
    assert!(dec_backup.to_string_lossy().contains("pre-decrypt"));
    assert!(cipher::is_encrypted_db(&dec_backup));
    assert!(!cipher::is_encrypted_db(&dir.join("clipboard.db")));
    drop(now);
    let plain = Store::open(&dir.join("clipboard.db")).unwrap();
    assert_eq!(plain.count().unwrap(), 1);
    assert_eq!(
        plain.get_by_hash("hash-secret").unwrap().unwrap().text,
        Some(format!("{MARKER}\n第二行中文内容"))
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn backup_to_keeps_encrypted_database_encrypted() {
    let dir = temp_dir("backup");
    let key = passcode_fixture(&dir, "backup passcode");
    let store = seeded_store(&dir);
    store.rewrap(Some(key.db())).unwrap();
    let backup = dir.join("import-backup.db");
    store.backup_to(&backup).unwrap();
    assert!(
        cipher::is_encrypted_db(&backup),
        "加密库的 VACUUM INTO 备份必须仍是密文"
    );
    let bytes = fs::read(&backup).unwrap();
    assert!(!bytes
        .windows(MARKER.len())
        .any(|window| window == MARKER.as_bytes()));
    let restored = Store::open_encrypted(&backup, key.db()).unwrap();
    assert_eq!(restored.count().unwrap(), 1);
    let _ = fs::remove_dir_all(&dir);
}

/// 只读目录需要 unix 权限位；Windows 上不编译（不丢测试，只是不适用）。
#[cfg(unix)]
#[test]
fn failed_rewrap_keeps_plaintext_db_and_connection() {
    let dir = temp_dir("fail");
    let key = passcode_fixture(&dir, "fail passcode");
    let store = seeded_store(&dir);
    let db_path = dir.join("clipboard.db");
    let before = fs::read(&db_path).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o555)).unwrap();
        let failed = store.rewrap(Some(key.db()));
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(failed.is_err(), "只读目录下迁移必须失败");
        // 回退：旧库字节未变、连接仍可用、仍是明文。
        assert_eq!(fs::read(&db_path).unwrap(), before);
        assert!(!cipher::is_encrypted_db(&db_path));
        assert_eq!(store.count().unwrap(), 1);
        assert!(store.get_by_hash("hash-secret").unwrap().is_some());
        // 无临时文件残留
        let leftovers: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.contains(".rewrap-"))
            .collect();
        assert!(leftovers.is_empty(), "残留临时文件 {leftovers:?}");
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn passcode_derived_keys_are_stable_distinct_and_never_the_verifier() {
    let dir = temp_dir("derive");
    let lock = PasscodeStore::with_iterations(dir.join("clipboard-lock.json"), 100);
    lock.set("pass-1234").unwrap();
    let key = lock.unlock("pass-1234").unwrap().unwrap();
    let again = lock.unlock("pass-1234").unwrap().unwrap();
    assert_eq!(key.db(), again.db());
    assert_eq!(key.image(), again.image());
    assert_ne!(key.db(), key.image());
    assert!(lock.unlock("pass-1235").unwrap().is_none());
    assert!(lock.unlock("").unwrap().is_none());
    // 口令文件里的 verifier 不等于密钥材料。
    let raw = fs::read(dir.join("clipboard-lock.json")).unwrap();
    let expected_hex: String = key.db().iter().map(|b| format!("{b:02x}")).collect();
    assert!(!String::from_utf8_lossy(&raw)
        .to_lowercase()
        .contains(&expected_hex));
    // 换口令（新 salt）→ key 全变。
    lock.set("pass-1234").unwrap();
    let rotated = lock.unlock("pass-1234").unwrap().unwrap();
    assert_ne!(key.db(), rotated.db());
    assert_ne!(key.image(), rotated.image());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
#[ignore]
fn ten_thousand_row_search_latency_plaintext_vs_encrypted() {
    use std::time::Instant;
    let dir = temp_dir("perf");
    let key = passcode_fixture(&dir, "perf-pass-1234");
    let store = Store::open(&dir.join("clipboard.db")).unwrap();
    let start = Instant::now();
    for i in 0..10_000u32 {
        let body = format!(
            "clipboard entry #{i} lorem ipsum {}",
            if i == 0 {
                "needle-unique-oldest"
            } else {
                "ordinary"
            }
        );
        let draft = ClipDraft {
            kind: ClipKind::Text,
            text: Some(body.clone()),
            preview: body,
            image_file: None,
            image_width: None,
            image_height: None,
            content_hash: format!("h{i}"),
            source_bundle_id: None,
            source_app_name: Some("Terminal".to_string()),
            truncated: false,
            rtf: None,
            html: None,
            rtf_dropped: false,
        };
        store.upsert(&draft, 1.0 + i as f64).unwrap();
    }
    eprintln!("insert 10000 plaintext rows: {:?}", start.elapsed());
    let query = |store: &Store, needle: &str, limit: i64| {
        let t = Instant::now();
        let rows = store
            .search_candidates(needle, None, None, None, None, None, limit)
            .unwrap();
        (t.elapsed(), rows.len())
    };
    let (plain_hit, n) = query(&store, "needle-unique-oldest", 50);
    eprintln!("plaintext search (oldest row, full scan): {plain_hit:?} rows={n}");
    assert_eq!(n, 1);
    let (plain_broad, n) = query(&store, "ordinary", 100);
    eprintln!("plaintext search (broad, limit 100): {plain_broad:?} rows={n}");
    assert_eq!(n, 100);

    store.rewrap(Some(key.db())).unwrap();
    let (enc_hit, n) = query(&store, "needle-unique-oldest", 50);
    eprintln!("encrypted search (oldest row, full scan): {enc_hit:?} rows={n}");
    assert_eq!(n, 1);
    let (enc_broad, n) = query(&store, "ordinary", 100);
    eprintln!("encrypted search (broad, limit 100): {enc_broad:?} rows={n}");
    assert_eq!(n, 100);
    let t = Instant::now();
    let page = store
        .list_sorted(
            None,
            None,
            None,
            None,
            None,
            yilan_core::clipboard::ClipSortMode::LastCopiedAt,
            yilan_core::clipboard::ClipPinTo::Top,
            100,
            0,
        )
        .unwrap();
    eprintln!(
        "encrypted list page 100: {:?} rows={}",
        t.elapsed(),
        page.len()
    );
    assert_eq!(page.len(), 100);

    // 重启（重新打开加密库）后再测一次：冷连接首次查询。
    drop(store);
    let store = Store::open_encrypted(&dir.join("clipboard.db"), key.db()).unwrap();
    let t = Instant::now();
    let rows = store
        .search_candidates("needle-unique-oldest", None, None, None, None, None, 50)
        .unwrap();
    eprintln!(
        "encrypted reopen first search: {:?} rows={}",
        t.elapsed(),
        rows.len()
    );
    assert_eq!(rows.len(), 1);
    let _ = fs::remove_dir_all(&dir);
}
