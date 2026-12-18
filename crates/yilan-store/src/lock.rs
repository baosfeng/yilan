//! 口令锁屏（M16.4 · G9 阶段 A）口令校验文件：PBKDF2-HMAC-SHA256 + 随机 salt，独立文件 0600。
//!
//! 只存 verifier（哈希 + 参数），不存明文口令；库仍是明文（G9 B 静态加密不在本批）。

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;

type HmacSha256 = Hmac<Sha256>;

/// 口令文件名（放在 `<config_dir>/yilan/` 下，与数据库分离）。
pub const PASSCODE_FILE: &str = "clipboard-lock.json";
/// 默认迭代次数（OWASP 2023 对 PBKDF2-HMAC-SHA256 的建议量级）。
pub const PASSCODE_ITERATIONS: u32 = 600_000;
const KDF: &str = "pbkdf2-hmac-sha256";
const SALT_LEN: usize = 16;
const HASH_LEN: usize = 32;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct PasscodeRecord {
    version: u32,
    kdf: String,
    iterations: u32,
    salt: String,
    hash: String,
}

/// 口令文件读写句柄；测试可用低迭代次数构造。
#[derive(Clone, Debug)]
pub struct PasscodeStore {
    path: PathBuf,
    iterations: u32,
}

impl PasscodeStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            iterations: PASSCODE_ITERATIONS,
        }
    }

    pub fn with_iterations(path: impl Into<PathBuf>, iterations: u32) -> Self {
        Self {
            path: path.into(),
            iterations: iterations.max(1),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn exists(&self) -> bool {
        self.path.is_file()
    }

    /// 写入 verifier（原子替换，创建即 0600）：每次生成新 salt，不保留旧文件。
    pub fn set(&self, passcode: &str) -> Result<(), String> {
        let mut salt = [0u8; SALT_LEN];
        fill_random(&mut salt).map_err(|err| format!("生成口令盐失败：{err}"))?;
        let hash = pbkdf2_sha256(passcode.as_bytes(), &salt, self.iterations);
        let record = PasscodeRecord {
            version: 1,
            kdf: KDF.to_string(),
            iterations: self.iterations,
            salt: BASE64.encode(salt),
            hash: BASE64.encode(hash),
        };
        let json = serde_json::to_vec_pretty(&record)
            .map_err(|err| format!("口令文件序列化失败：{err}"))?;
        let dir = self.path.parent().unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(dir).map_err(|err| format!("创建口令目录失败：{err}"))?;
        let temp = dir.join(format!(".clipboard-lock-{}.tmp", uuid::Uuid::new_v4()));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let write_result = (|| -> std::io::Result<()> {
            let mut file = options.open(&temp)?;
            file.write_all(&json)?;
            file.sync_all()?;
            fs::rename(&temp, &self.path)?;
            Ok(())
        })();
        if let Err(err) = write_result {
            let _ = fs::remove_file(&temp);
            return Err(format!("写入口令文件失败：{err}"));
        }
        Ok(())
    }

    /// 校验口令；文件缺失 / 损坏 / 参数不认识一律 false（失败关闭，不放行）。
    pub fn verify(&self, passcode: &str) -> Result<bool, String> {
        let bytes = match fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Err(err) => return Err(format!("读取口令文件失败：{err}")),
        };
        let Ok(record) = serde_json::from_slice::<PasscodeRecord>(&bytes) else {
            return Ok(false);
        };
        if record.version != 1 || record.kdf != KDF || record.iterations == 0 {
            return Ok(false);
        }
        let Ok(salt) = BASE64.decode(record.salt.as_bytes()) else {
            return Ok(false);
        };
        let Ok(expected) = BASE64.decode(record.hash.as_bytes()) else {
            return Ok(false);
        };
        if salt.len() < 8 || expected.len() != HASH_LEN {
            return Ok(false);
        }
        let iterations = record.iterations.min(10_000_000);
        let actual = pbkdf2_sha256(passcode.as_bytes(), &salt, iterations);
        Ok(constant_time_eq(&actual, &expected))
    }

    /// 删除口令文件；不存在视为成功。
    pub fn clear(&self) -> Result<(), String> {
        match fs::remove_file(&self.path) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(format!("删除口令文件失败：{err}")),
        }
    }
}

/// PBKDF2-HMAC-SHA256（单块 32 字节）。无外部 KDF crate，只用现有 hmac + sha2。
pub fn pbkdf2_sha256(password: &[u8], salt: &[u8], iterations: u32) -> [u8; HASH_LEN] {
    let mut first = HmacSha256::new_from_slice(password).expect("HMAC 接受任意长度密钥");
    first.update(salt);
    first.update(&[0, 0, 0, 1]);
    let mut block: [u8; HASH_LEN] = first.finalize().into_bytes().into();
    let mut out = block;
    for _ in 1..iterations.max(1) {
        let mut mac = HmacSha256::new_from_slice(password).expect("HMAC 接受任意长度密钥");
        mac.update(&block);
        block = mac.finalize().into_bytes().into();
        for (slot, byte) in out.iter_mut().zip(block.iter()) {
            *slot ^= *byte;
        }
    }
    out
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn fill_random(buffer: &mut [u8]) -> std::io::Result<()> {
    getrandom::fill(buffer).map_err(|err| std::io::Error::other(err.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("yilan-lock-{tag}-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("建临时目录");
        dir.join(PASSCODE_FILE)
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    #[test]
    fn pbkdf2_matches_known_vectors() {
        assert_eq!(
            hex(&pbkdf2_sha256(b"password", b"salt", 1)),
            "120fb6cffcf8b32c43e7225256c4f837a86548c92ccc35480805987cb70be17b"
        );
        assert_eq!(
            hex(&pbkdf2_sha256(b"password", b"salt", 2)),
            "ae4d0c95af6b46d32d0adff928f06dd02a303f8ef3c251dfd6e2d85a95474c43"
        );
    }

    #[test]
    fn set_verify_clear_round_trip() {
        let path = temp_path("roundtrip");
        let store = PasscodeStore::with_iterations(&path, 1_000);
        assert!(!store.exists());
        store.set("correct horse").expect("写入口令");
        assert!(store.exists());
        assert!(store.verify("correct horse").unwrap());
        assert!(!store.verify("wrong horse").unwrap());
        assert!(!store.verify("").unwrap());
        // 文件里没有明文口令，只存 verifier。
        let raw = fs::read_to_string(&path).unwrap();
        assert!(!raw.contains("correct horse"));
        assert!(raw.contains("pbkdf2-hmac-sha256"));
        store.clear().expect("清除口令");
        assert!(!store.exists());
        assert!(!store.verify("correct horse").unwrap());
        // 再清一次也成功（幂等）。
        store.clear().expect("重复清除");
    }

    #[test]
    fn salt_changes_between_writes() {
        let path = temp_path("salt");
        let store = PasscodeStore::with_iterations(&path, 100);
        store.set("same-pass").unwrap();
        let first = fs::read_to_string(&path).unwrap();
        store.set("same-pass").unwrap();
        let second = fs::read_to_string(&path).unwrap();
        assert_ne!(first, second);
        assert!(store.verify("same-pass").unwrap());
    }

    #[cfg(unix)]
    #[test]
    fn verifier_file_is_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let path = temp_path("perm");
        let store = PasscodeStore::with_iterations(&path, 100);
        store.set("pass-1234").unwrap();
        let mode = fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600, "口令文件必须是 0600，实际 {mode:o}");
    }

    #[test]
    fn corrupt_or_missing_file_fails_closed() {
        let path = temp_path("corrupt");
        let store = PasscodeStore::with_iterations(&path, 100);
        fs::write(&path, "not json").unwrap();
        assert!(!store.verify("anything").unwrap());
        fs::write(
            &path,
            r#"{"version":1,"kdf":"pbkdf2-hmac-sha256","iterations":1,"salt":"AAAA","hash":"AAAA"}"#,
        )
        .unwrap();
        assert!(!store.verify("anything").unwrap());
    }
}
