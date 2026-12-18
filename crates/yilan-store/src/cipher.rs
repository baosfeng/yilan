//! 剪贴板静态加密（M16.4 · G9 阶段 B）：数据库密文识别 + 图片/缩略图文件 AES-256-GCM。
//!
//! 数据库走 SQLCipher（整库页加密）；图片文件不经过 SQLite，单独封口：
//! `magic(8) || nonce(12) || ciphertext || tag(16)`，每次写入随机 nonce。
//! 口令推导 key 在 `lock.rs`，这里只做对称加解密与备份命名。

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};

/// 明文 SQLite 文件头；密文库（SQLCipher）头 16 字节是随机 salt，不是这个。
pub const SQLITE_HEADER: &[u8; 16] = b"SQLite format 3\0";
/// 图片密文头（8 字节）。
pub const SEALED_MAGIC: &[u8; 8] = b"YLANE001";
const NONCE_LEN: usize = 12;
const TAG_LEN: usize = 16;

/// 文件是否被 SQLCipher 加密：存在、至少 16 字节、头 16 字节不是明文 SQLite 头。
pub fn is_encrypted_db(path: &Path) -> bool {
    let Ok(mut file) = File::open(path) else {
        return false;
    };
    let mut header = [0u8; 16];
    if file.read_exact(&mut header).is_err() {
        return false;
    }
    &header != SQLITE_HEADER
}

/// 字节块是否为本文格式的密文（只看头）。
pub fn is_sealed(bytes: &[u8]) -> bool {
    bytes.starts_with(SEALED_MAGIC)
}

/// 32 字节原始 key → SQLCipher 的 `x'hex'` 表达式（不含外层引号）。
pub fn db_key_expr(key: &[u8; 32]) -> String {
    let mut out = String::with_capacity(2 + 64);
    out.push_str("x'");
    for byte in key {
        out.push_str(&format!("{byte:02x}"));
    }
    out.push('\'');
    out
}

/// AES-256-GCM 封口：随机 nonce；同一明文两次密文不同。
pub fn seal(key: &[u8; 32], plaintext: &[u8]) -> Result<Vec<u8>, String> {
    let mut nonce = [0u8; NONCE_LEN];
    getrandom::fill(&mut nonce).map_err(|err| format!("生成随机 nonce 失败：{err}"))?;
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|_| "图片密钥长度不正确".to_string())?;
    let sealed = cipher
        .encrypt(
            Nonce::from_slice(&nonce),
            aes_gcm::aead::Payload {
                msg: plaintext,
                aad: SEALED_MAGIC,
            },
        )
        .map_err(|_| "图片加密失败".to_string())?;
    let mut out = Vec::with_capacity(SEALED_MAGIC.len() + NONCE_LEN + sealed.len());
    out.extend_from_slice(SEALED_MAGIC);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&sealed);
    Ok(out)
}

/// 解封：key 不对 / 密文被改 / 长度不足都返回 Err，不返回半截明文。
pub fn open(key: &[u8; 32], data: &[u8]) -> Result<Vec<u8>, String> {
    let head = SEALED_MAGIC.len() + NONCE_LEN;
    if !is_sealed(data) || data.len() < head + TAG_LEN {
        return Err("不是有效的加密图片".to_string());
    }
    let nonce = Nonce::from_slice(&data[SEALED_MAGIC.len()..head]);
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|_| "图片密钥长度不正确".to_string())?;
    cipher
        .decrypt(
            nonce,
            aes_gcm::aead::Payload {
                msg: &data[head..],
                aad: SEALED_MAGIC,
            },
        )
        .map_err(|_| "图片解密失败（口令不匹配或文件损坏）".to_string())
}

/// 明文 SQLite 头判定（备份文件校验 / 测试用）。
pub fn has_sqlite_header(bytes: &[u8]) -> bool {
    bytes.starts_with(SQLITE_HEADER)
}

/// 迁移前备份的落点：与库同目录，`<库名>-<label>-<时间戳>.db`，重名追加序号。
pub fn backup_path(db_path: &Path, label: &str) -> PathBuf {
    let dir = db_path.parent().unwrap_or_else(|| Path::new("."));
    let stem = db_path
        .file_stem()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "clipboard".to_string());
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0);
    for attempt in 1..=9999u32 {
        let name = if attempt == 1 {
            format!("{stem}-{label}-{stamp}.db")
        } else {
            format!("{stem}-{label}-{stamp}-{attempt}.db")
        };
        let candidate = dir.join(name);
        if !candidate.exists() {
            return candidate;
        }
    }
    dir.join(format!("{stem}-{label}-{stamp}-overflow.db"))
}

/// 某类备份里最新的一份（按文件名里的时间戳排序，够用且不依赖 mtime）。
pub fn latest_backup(db_path: &Path, label: &str) -> Option<PathBuf> {
    let dir = db_path.parent()?;
    let stem = db_path.file_stem()?.to_string_lossy().into_owned();
    let prefix = format!("{stem}-{label}-");
    let entries = std::fs::read_dir(dir).ok()?;
    entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            (name.starts_with(&prefix) && name.ends_with(".db")).then(|| entry.path())
        })
        .max()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seal_round_trips_and_hides_plaintext() {
        let key = [9u8; 32];
        let plaintext = b"\x89PNG\r\n\x1a\nIMAGE-BODY-SECRET-1234567890";
        let sealed = seal(&key, plaintext).unwrap();
        assert!(is_sealed(&sealed));
        assert!(!sealed
            .windows(plaintext.len())
            .any(|window| window == plaintext));
        assert_eq!(open(&key, &sealed).unwrap(), plaintext);
        // 同一明文再次封口 nonce 不同
        let again = seal(&key, plaintext).unwrap();
        assert_ne!(sealed, again);
    }

    #[test]
    fn open_rejects_wrong_key_tamper_and_short_input() {
        let key = [9u8; 32];
        let sealed = seal(&key, b"hello").unwrap();
        assert!(open(&[8u8; 32], &sealed).is_err());
        let mut tampered = sealed.clone();
        let last = tampered.len() - 1;
        tampered[last] ^= 0x01;
        assert!(open(&key, &tampered).is_err());
        assert!(open(&key, &sealed[..SEALED_MAGIC.len() + NONCE_LEN]).is_err());
        assert!(open(&key, b"not-sealed-at-all").is_err());
    }

    #[test]
    fn db_key_expr_is_hex_and_sqlcipher_header_is_not_sqlite() {
        assert_eq!(db_key_expr(&[0xab; 32]), format!("x'{}'", "ab".repeat(32)));
        assert!(has_sqlite_header(b"SQLite format 3\0rest"));
        let dir = std::env::temp_dir().join(format!("yilan-cipher-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let plain = dir.join("plain.db");
        std::fs::write(&plain, b"SQLite format 3\0rest").unwrap();
        assert!(!is_encrypted_db(&plain));
        let enc = dir.join("enc.db");
        std::fs::write(&enc, [7u8; 64]).unwrap();
        assert!(is_encrypted_db(&enc));
        assert!(!is_encrypted_db(&dir.join("missing.db")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
