//! 配对：4 位 PIN、`pairingKey`（32 字节 ↔ 64 hex）校验、PIN 爆破限速。
//!
//! 契约 §2.7 + §3「PIN 爆破」：同 `senderDeviceId` 5 次错误 / 60s → 作废旧会话并返回 4006，
//! 冷却 5 分钟。限速是老仓没有、新仓**唯一有意偏离**（实现记录 `:186` 自认无限速）。

use crate::transfer::hex;

/// PIN 位数（4 位，含前导零）。
pub const PIN_LEN: usize = 4;
/// 连续错 5 次即锁定。
pub const MAX_PIN_FAILURES: u32 = 5;
/// 5 次错误必须落在 60s 窗口内。
pub const PIN_FAILURE_WINDOW_MS: i64 = 60_000;
/// 锁定冷却 5 分钟。
pub const PIN_LOCKOUT_MS: i64 = 5 * 60_000;
/// `pairingKey` 32 字节 → 64 hex。
pub const PAIRING_KEY_BYTES: usize = 32;
pub const PAIRING_KEY_HEX_LEN: usize = PAIRING_KEY_BYTES * 2;

/// 由熵生成 4 位 PIN：同一 seed 恒等（纯函数），范围 0000…9999。
pub fn pin_from_seed(seed: u64) -> String {
    let mixed = splitmix64(seed);
    format!("{:04}", mixed % 10_000)
}

/// 连续取用多枚 PIN（如重发/重新生成）时用序号派生，避免同 seed 重复。
pub fn pin_from_seed_index(seed: u64, index: u32) -> String {
    pin_from_seed(seed ^ (u64::from(index).wrapping_mul(0x9E37_79B9_7F4A_7C15)))
}

fn splitmix64(seed: u64) -> u64 {
    let mut state = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    state = (state ^ (state >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    state = (state ^ (state >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    state ^ (state >> 31)
}

/// PIN 必须恰好 4 个 ASCII 数字。
pub fn is_valid_pin(raw: &str) -> bool {
    raw.len() == PIN_LEN && raw.bytes().all(|byte| byte.is_ascii_digit())
}

/// 32 字节密钥 → 64 位小写 hex。
pub fn pairing_key_hex(key: &[u8; PAIRING_KEY_BYTES]) -> String {
    hex::encode(key)
}

/// `pairingKey` 解析失败原因。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PairingKeyError {
    /// 不是 64 个 hex 字符。
    InvalidLength(usize),
    /// 含非 hex 字符。
    NotHex,
}

impl PairingKeyError {
    pub fn message(self) -> String {
        match self {
            Self::InvalidLength(len) => {
                format!("pairingKey 长度必须是 {PAIRING_KEY_HEX_LEN}，实际 {len}")
            }
            Self::NotHex => "pairingKey 含非十六进制字符".to_string(),
        }
    }
}

impl std::fmt::Display for PairingKeyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message())
    }
}

impl std::error::Error for PairingKeyError {}

/// 校验并解析 `pairingKey`：必须 64 hex，大小写都收，返回 32 字节。
pub fn parse_pairing_key(raw: &str) -> Result<[u8; PAIRING_KEY_BYTES], PairingKeyError> {
    if raw.len() != PAIRING_KEY_HEX_LEN {
        return Err(PairingKeyError::InvalidLength(raw.len()));
    }
    if !hex::is_hex(raw) {
        return Err(PairingKeyError::NotHex);
    }
    hex::decode_fixed(raw).ok_or(PairingKeyError::NotHex)
}

/// 一次 PIN 校验/签发请求的结论。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PinVerdict {
    /// 未锁定，可校验/可签发。
    Allowed,
    /// 本次错误已累计，但仍可继续尝试。
    Rejected,
    /// 已达 5 次，锁定 5 分钟并返回 4006。
    Locked,
}

/// 单设备的 PIN 尝试状态；本身不含时钟，时间由调用方传入（纯逻辑可测）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PinLimiter {
    failures: u32,
    first_failure_at: i64,
    locked_until: i64,
}

impl PinLimiter {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn failures(&self) -> u32 {
        self.failures
    }

    /// 锁定中不可签发新 PIN（契约：5 分钟内不再签发）。
    pub fn can_issue(&self, now_ms: i64) -> bool {
        now_ms >= self.locked_until
    }

    /// 当前锁定剩余毫秒（未锁定为 0）。
    pub fn lock_remaining_ms(&self, now_ms: i64) -> i64 {
        (self.locked_until - now_ms).max(0)
    }

    /// 记一次 PIN 错误：5 次 / 60s 内即锁定；窗口外自动重开计数。
    pub fn record_failure(&mut self, now_ms: i64) -> PinVerdict {
        if now_ms < self.locked_until {
            return PinVerdict::Locked;
        }
        if self.locked_until != 0 {
            // 冷却结束：重新计数。
            self.reset();
        }
        let window_expired = self.failures > 0
            && now_ms.saturating_sub(self.first_failure_at) >= PIN_FAILURE_WINDOW_MS;
        if self.failures == 0 || window_expired {
            self.failures = 0;
            self.first_failure_at = now_ms;
        }
        self.failures += 1;
        if self.failures >= MAX_PIN_FAILURES {
            self.locked_until = now_ms.saturating_add(PIN_LOCKOUT_MS);
            return PinVerdict::Locked;
        }
        PinVerdict::Rejected
    }

    /// PIN 正确：清空计数与锁定。
    pub fn record_success(&mut self) {
        self.reset();
    }

    fn reset(&mut self) {
        self.failures = 0;
        self.first_failure_at = 0;
        self.locked_until = 0;
    }
}

#[cfg(test)]
#[path = "tests/pairing.rs"]
mod tests;
