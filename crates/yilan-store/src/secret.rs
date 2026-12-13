//! `enc:v1:` 密文封装：AES-256-GCM + HKDF-SHA256 密钥派生。
//!
//! 口径（冻结，见 docs/12-M5契约.md「密文格式」）：
//! - 密文 = `enc:v1:` + base64(nonce(12) ‖ ciphertext ‖ tag(16))，**不使用 AAD**；
//! - 密钥 = HKDF-SHA256(ikm = `machine_seed` ‖ `file_seed`,
//!   salt = `com.example.NetworkMonitor.credentials`, info = `billing-credential-v1`)；
//! - salt / info 逐字沿用老项目，改了等于让已存密文全部解不开；
//! - `credentials.key` 32 字节随机，**创建时即 0600**（不留先默认权限再 chmod 的窗口期）。
//!
//! 本模块只做「字节 → 密文」的纯变换与密钥文件读写，不含凭据来源与业务口径。

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use hkdf::Hkdf;
use sha2::Sha256;

/// 密文前缀；无此前缀的值按历史明文处理。
pub const PREFIX: &str = "enc:v1:";
/// 密钥文件名（放在 `<data_dir>/yilan/` 下）。
pub const KEY_FILE: &str = "credentials.key";

const SALT: &[u8] = b"com.example.NetworkMonitor.credentials";
const INFO: &[u8] = b"billing-credential-v1";
const NONCE_LEN: usize = 12;
const TAG_LEN: usize = 16;
const KEY_LEN: usize = 32;

/// 是否已是 `enc:v1:` 密文。
pub fn is_encrypted(value: &str) -> bool {
    value.starts_with(PREFIX)
}

/// 派生后的 32 字节 AES 密钥；`Debug` 不打印密钥本身。
#[derive(Clone)]
pub struct SecretCipher {
    key: [u8; KEY_LEN],
}

impl std::fmt::Debug for SecretCipher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SecretCipher(…)")
    }
}

impl SecretCipher {
    /// 直接给定密钥（单测与「密钥已在上层缓存」的场景）。
    pub fn new(key: [u8; KEY_LEN]) -> Self {
        Self { key }
    }

    /// HKDF-SHA256(machine_seed ‖ file_seed) → 32 字节密钥。
    pub fn derive(machine_seed: &[u8], file_seed: &[u8]) -> Self {
        let mut ikm = Vec::with_capacity(machine_seed.len() + file_seed.len());
        ikm.extend_from_slice(machine_seed);
        ikm.extend_from_slice(file_seed);
        let hkdf = Hkdf::<Sha256>::new(Some(SALT), &ikm);
        let mut key = [0u8; KEY_LEN];
        // 32 字节远小于 HKDF 上限（255 * 32），expand 不会失败。
        let _ = hkdf.expand(INFO, &mut key);
        Self { key }
    }

    /// 打开密钥文件（不存在则创建 32 字节随机种子，权限 0600）。
    ///
    /// 读失败 / 建失败返回 IO 错误，调用方降级为「未配置」。
    pub fn open(key_path: &Path, machine_seed: &[u8]) -> std::io::Result<Self> {
        let file_seed = load_or_create_seed(key_path)?;
        Ok(Self::derive(machine_seed, &file_seed))
    }

    /// 加密；返回 `enc:v1:…`。失败返回 None（AES 只会在内存不足时失败）。
    pub fn encrypt(&self, plaintext: &str) -> Option<String> {
        let cipher = Aes256Gcm::new_from_slice(&self.key).ok()?;
        let mut nonce = [0u8; NONCE_LEN];
        fill_random(&mut nonce).ok()?;
        let sealed = cipher
            .encrypt(Nonce::from_slice(&nonce), plaintext.as_bytes())
            .ok()?;
        let mut combined = Vec::with_capacity(NONCE_LEN + sealed.len());
        combined.extend_from_slice(&nonce);
        combined.extend_from_slice(&sealed);
        Some(format!("{PREFIX}{}", BASE64.encode(combined)))
    }

    /// 解密；格式错误 / 被篡改 / 换机换钥一律返回 None（不 panic）。
    pub fn decrypt(&self, stored: &str) -> Option<String> {
        let body = stored.strip_prefix(PREFIX)?;
        let combined = BASE64.decode(body).ok()?;
        if combined.len() < NONCE_LEN + TAG_LEN {
            return None;
        }
        let (nonce, sealed) = combined.split_at(NONCE_LEN);
        let cipher = Aes256Gcm::new_from_slice(&self.key).ok()?;
        let plain = cipher.decrypt(Nonce::from_slice(nonce), sealed).ok()?;
        String::from_utf8(plain).ok()
    }

    /// 兼容历史明文：已加密则解密，未加密则原值返回（并标记需要就地加密）。
    ///
    /// 返回 `(明文, 是否需要回写密文)`。
    pub fn open_value(&self, stored: &str) -> Option<(String, bool)> {
        if is_encrypted(stored) {
            self.decrypt(stored).map(|value| (value, false))
        } else {
            Some((stored.to_string(), true))
        }
    }
}

/// 读密钥文件；缺失或长度异常时新建 32 字节随机种子（创建时 0600）。
pub fn load_or_create_seed(path: &Path) -> std::io::Result<Vec<u8>> {
    match fs::read(path) {
        Ok(bytes) if bytes.len() == KEY_LEN => return Ok(bytes),
        // 长度不对 = 文件损坏；重新生成即可（旧密文解不开，按未配置处理）。
        Ok(_) => {}
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(err) => return Err(err),
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut seed = [0u8; KEY_LEN];
    fill_random(&mut seed)?;
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // 创建瞬间即 0600：不先落默认权限再 chmod。
        options.mode(0o600);
    }
    match options.open(path) {
        Ok(mut file) => {
            file.write_all(&seed)?;
            file.sync_all()?;
            Ok(seed.to_vec())
        }
        // 并发创建：以已存在的文件为准。
        Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => fs::read(path),
        Err(err) => Err(err),
    }
}

fn fill_random(buffer: &mut [u8]) -> std::io::Result<()> {
    getrandom::fill(buffer).map_err(|err| std::io::Error::other(err.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("yilan-secret-{tag}-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("建临时目录");
        dir
    }

    fn cipher() -> SecretCipher {
        SecretCipher::derive(b"machine-seed", &[7u8; 32])
    }

    #[test]
    fn round_trip_keeps_plaintext_exact() {
        let cipher = cipher();
        let plaintext = "sk-测试-token_0123456789";
        let sealed = cipher.encrypt(plaintext).expect("加密");
        assert!(is_encrypted(&sealed));
        assert!(sealed.starts_with(PREFIX));
        assert_eq!(cipher.decrypt(&sealed).as_deref(), Some(plaintext));
        // 空串也要能往返
        let empty = cipher.encrypt("").expect("加密空串");
        assert_eq!(cipher.decrypt(&empty).as_deref(), Some(""));
    }

    #[test]
    fn ciphertext_does_not_contain_plaintext() {
        let cipher = cipher();
        let plaintext = "sk-live-PLAINTEXT-MARKER-9f8e7d";
        let sealed = cipher.encrypt(plaintext).expect("加密");
        assert!(!sealed.contains("PLAINTEXT-MARKER"));
        assert!(!sealed.contains(plaintext));
        assert!(!sealed.contains("sk-live"));
    }

    #[test]
    fn different_nonce_per_encryption() {
        let cipher = cipher();
        let a = cipher.encrypt("same").expect("加密");
        let b = cipher.encrypt("same").expect("加密");
        assert_ne!(a, b);
        assert_eq!(cipher.decrypt(&a), cipher.decrypt(&b));
    }

    #[test]
    fn wrong_key_cannot_decrypt() {
        let sealed = cipher().encrypt("secret-value").expect("加密");
        let other = SecretCipher::derive(b"another-machine", &[7u8; 32]);
        assert_eq!(other.decrypt(&sealed), None);
        // 篡改密文同样解不开，且不 panic
        let mut tampered = sealed.clone().into_bytes();
        let last = tampered.len() - 2;
        tampered[last] = if tampered[last] == b'A' { b'B' } else { b'A' };
        let tampered = String::from_utf8(tampered).expect("仍是 UTF-8");
        assert_eq!(cipher().decrypt(&tampered), None);
    }

    #[test]
    fn malformed_values_return_none() {
        let cipher = cipher();
        assert_eq!(cipher.decrypt("not-encrypted"), None);
        assert_eq!(cipher.decrypt("enc:v1:!!!not-base64!!!"), None);
        assert_eq!(cipher.decrypt("enc:v1:"), None);
        // 缺 tag 的短密文
        assert_eq!(cipher.decrypt("enc:v1:AQIDBAUGBwgJCgsM"), None);
    }

    #[test]
    fn same_inputs_derive_same_key() {
        let a = SecretCipher::derive(b"seed", b"file");
        let b = SecretCipher::derive(b"seed", b"file");
        let sealed = a.encrypt("value").expect("加密");
        assert_eq!(b.decrypt(&sealed).as_deref(), Some("value"));
        // 任一侧变化都不再互通
        let c = SecretCipher::derive(b"seed2", b"file");
        assert_eq!(c.decrypt(&sealed), None);
    }

    #[test]
    fn legacy_plaintext_is_reported_for_rewrite() {
        let cipher = cipher();
        assert_eq!(
            cipher.open_value("legacy-plain"),
            Some(("legacy-plain".to_string(), true))
        );
        let sealed = cipher.encrypt("legacy-plain").expect("加密");
        assert_eq!(
            cipher.open_value(&sealed),
            Some(("legacy-plain".to_string(), false))
        );
    }

    #[test]
    fn key_file_is_created_then_reused() {
        let dir = temp_dir("key-reuse");
        let path = dir.join(KEY_FILE);
        let first = load_or_create_seed(&path).expect("建密钥文件");
        assert_eq!(first.len(), KEY_LEN);
        let second = load_or_create_seed(&path).expect("读回密钥文件");
        assert_eq!(first, second);
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn key_file_is_never_group_or_world_readable() {
        let dir = temp_dir("key-mode");
        let path = dir.join(KEY_FILE);
        load_or_create_seed(&path).expect("建密钥文件");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&path).expect("取元数据").permissions().mode();
            assert_eq!(mode & 0o777, 0o600, "密钥文件必须是 0600，实际 {mode:o}");
        }
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn open_derives_from_machine_seed_and_file_seed() {
        let dir = temp_dir("open");
        let path = dir.join(KEY_FILE);
        let a = SecretCipher::open(&path, b"machine-uuid").expect("打开");
        let sealed = a.encrypt("token-abc").expect("加密");
        // 同一密钥文件 + 同一机器种子 → 可解
        let b = SecretCipher::open(&path, b"machine-uuid").expect("再打开");
        assert_eq!(b.decrypt(&sealed).as_deref(), Some("token-abc"));
        // 换机（machine_seed 变）→ 解不开，但密钥文件本身不变
        let c = SecretCipher::open(&path, b"other-machine").expect("换机打开");
        assert_eq!(c.decrypt(&sealed), None);
        assert_eq!(load_or_create_seed(&path).expect("读回").len(), KEY_LEN);
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn debug_does_not_leak_key() {
        let text = format!("{:?}", cipher());
        assert!(!text.contains("sk-"));
        assert_eq!(text, "SecretCipher(…)");
    }
}
