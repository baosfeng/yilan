//! 扫码接收：32 hex token、10 分钟有效、最多 5 个并发、2 GiB 上限。
//!
//! 契约 §2.1/§3-4/§3-5：扫码页 `GET /scan?t=`、直传 `POST /scan/upload?t=&name=`；
//! token 失效（含过期）一律 4001，超限 4008（HTTP 413）。

use crate::transfer::hex;
use crate::transfer::limits::{admit_scan, RejectReason, MAX_SCAN_TOKENS, SCAN_MAX_FILE_BYTES};
use crate::transfer::naming::{self, MAX_NAME_BYTES};
use crate::transfer::protocol::ErrorCode;

/// token 32 个 hex 字符 = 16 字节熵。
pub const SCAN_TOKEN_BYTES: usize = 16;
pub const SCAN_TOKEN_HEX_LEN: usize = SCAN_TOKEN_BYTES * 2;
/// 有效期 10 分钟。
pub const SCAN_TTL_MS: i64 = 10 * 60_000;
/// 扫码名截断 200 字节（与落盘名上限一致）。
pub const SCAN_NAME_MAX_BYTES: usize = MAX_NAME_BYTES;

/// 一枚扫码 token（有效期由 `issued_at + expires_at` 表达）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScanToken {
    pub token: String,
    pub issued_at: i64,
    pub expires_at: i64,
}

impl ScanToken {
    /// 由 16 字节熵签发；同一熵 + 同一时刻结果一致（纯函数）。
    pub fn issue(entropy: [u8; SCAN_TOKEN_BYTES], now_ms: i64) -> Self {
        Self {
            token: hex::encode(&entropy),
            issued_at: now_ms,
            expires_at: now_ms.saturating_add(SCAN_TTL_MS),
        }
    }

    pub fn is_expired(&self, now_ms: i64) -> bool {
        now_ms >= self.expires_at
    }

    /// 剩余秒数（向上取整）；过期返回 0。
    pub fn remaining_secs(&self, now_ms: i64) -> i64 {
        let left = self.expires_at.saturating_sub(now_ms);
        if left <= 0 {
            0
        } else {
            (left + 999) / 1000
        }
    }

    /// 校验出示的 token：形状不对、不匹配、过期都返回 4001。
    pub fn validate(&self, presented: &str, now_ms: i64) -> Result<(), ErrorCode> {
        if !is_valid_scan_token(presented) || !constant_time_eq(presented, &self.token) {
            return Err(ErrorCode::Unauthorized);
        }
        if self.is_expired(now_ms) {
            return Err(ErrorCode::Unauthorized);
        }
        Ok(())
    }
}

/// token 形状：恰好 32 个 hex 字符。
pub fn is_valid_scan_token(raw: &str) -> bool {
    raw.len() == SCAN_TOKEN_HEX_LEN && hex::is_hex(raw)
}

/// 定长比较，避免按前缀提前返回。
fn constant_time_eq(left: &str, right: &str) -> bool {
    if left.len() != right.len() {
        return false;
    }
    left.bytes()
        .zip(right.bytes())
        .fold(0_u8, |acc, (a, b)| acc | (a ^ b))
        == 0
}

/// 扫码落盘名：走同一套安全规则 + 200 字节截断（中文不切半个字）。
pub fn scan_name(raw: &str) -> String {
    naming::sanitize_with_limit(raw, SCAN_NAME_MAX_BYTES)
}

/// 并发 token ≤ 5。
pub fn admit_scan_token(active_tokens: usize) -> Result<(), RejectReason> {
    if active_tokens >= MAX_SCAN_TOKENS {
        return Err(RejectReason::TooManyScanTokens {
            active: active_tokens,
            limit: MAX_SCAN_TOKENS,
        });
    }
    Ok(())
}

/// 扫码单文件 ≤ 2 GiB（4008）。
pub fn admit_scan_size(size: u64) -> Result<(), RejectReason> {
    admit_scan(0, size)
}

/// 扫码直传的合并准入：先看并发 token，再看大小。
pub fn admit_scan_request(active_tokens: usize, size: u64) -> Result<(), RejectReason> {
    admit_scan_token(active_tokens)?;
    admit_scan_size(size)
}

/// 2 GiB 边界常量，供 UI 文案引用。
pub const SCAN_MAX_BYTES: u64 = SCAN_MAX_FILE_BYTES;

#[cfg(test)]
#[path = "tests/scan.rs"]
mod tests;
