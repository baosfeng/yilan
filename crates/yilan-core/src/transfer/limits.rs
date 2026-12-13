//! 大小与并发上限：单文件 16 GiB、单会话 200 文件、总量 = 可用空间 × 0.9、扫码 2 GiB。
//!
//! 契约 §3-4/§3-5 冻结。`admit` 是 `/offer` 的唯一准入判定：超限即拒绝新 offer，
//! 不排队、不建 `.part`（返回 4004 空间 / 4000 文件数与单文件 / 4008 扫码）。

use crate::transfer::protocol::ErrorCode;

pub const GIB: u64 = 1024 * 1024 * 1024;
/// 单文件上限 16 GiB。
pub const MAX_FILE_BYTES: u64 = 16 * GIB;
/// 单会话文件数上限 200。
pub const MAX_SESSION_FILES: usize = 200;
/// 总量上限 = 可用空间 × 90%。
pub const DISK_BUDGET_PERCENT: u64 = 90;
/// 扫码单文件上限 2 GiB。
pub const SCAN_MAX_FILE_BYTES: u64 = 2 * GIB;
/// 会话 / 上传 / 邻居 / 扫码 token 的并发上限。
pub const MAX_SESSIONS: usize = 8;
pub const MAX_CONCURRENT_UPLOADS: usize = 4;
pub const MAX_NEIGHBORS: usize = 64;
pub const MAX_SCAN_TOKENS: usize = 5;

/// 拒绝原因 → 契约错误码 + 中文诊断。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RejectReason {
    TooManySessions {
        active: usize,
        limit: usize,
    },
    TooManyFiles {
        count: usize,
        limit: usize,
    },
    /// `/offer` 单文件超 16 GiB（无专属错误码，走 4000）。
    FileTooLarge {
        size: u64,
        limit: u64,
    },
    /// 会话总量超出 可用空间 × 0.9。
    DiskFull {
        needed: u64,
        available: u64,
    },
    /// 扫码直传超 2 GiB（413 + 4008）。
    ScanTooLarge {
        size: u64,
        limit: u64,
    },
    TooManyScanTokens {
        active: usize,
        limit: usize,
    },
    TooManyUploads {
        active: usize,
        limit: usize,
    },
    NeighborTableFull {
        active: usize,
        limit: usize,
    },
    PayloadTooLarge {
        size: usize,
        limit: usize,
    },
}

impl RejectReason {
    pub fn code(&self) -> ErrorCode {
        match self {
            Self::DiskFull { .. } => ErrorCode::DiskFull,
            Self::ScanTooLarge { .. } => ErrorCode::ScanTooLarge,
            Self::TooManySessions { .. }
            | Self::TooManyFiles { .. }
            | Self::FileTooLarge { .. }
            | Self::TooManyScanTokens { .. }
            | Self::TooManyUploads { .. }
            | Self::NeighborTableFull { .. }
            | Self::PayloadTooLarge { .. } => ErrorCode::Unknown,
        }
    }

    pub fn message(&self) -> String {
        match self {
            Self::TooManySessions { active, limit } => {
                format!("并发会话已达上限 {limit}（当前 {active}）")
            }
            Self::TooManyFiles { count, limit } => {
                format!("文件数 {count} 超出单会话上限 {limit}")
            }
            Self::FileTooLarge { size, limit } => {
                format!("单文件 {size} 字节超出上限 {limit}")
            }
            Self::DiskFull { needed, available } => {
                format!("空间不足：需要 {needed} 字节，可用 {available}")
            }
            Self::ScanTooLarge { size, limit } => {
                format!("扫码直传 {size} 字节超出上限 {limit}")
            }
            Self::TooManyScanTokens { active, limit } => {
                format!("并发扫码 token 已达上限 {limit}（当前 {active}）")
            }
            Self::TooManyUploads { active, limit } => {
                format!("并发上传已达上限 {limit}（当前 {active}）")
            }
            Self::NeighborTableFull { active, limit } => {
                format!("邻居表已达上限 {limit}（当前 {active}）")
            }
            Self::PayloadTooLarge { size, limit } => {
                format!("报文 {size} 字节超出上限 {limit}")
            }
        }
    }
}

impl std::fmt::Display for RejectReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message())
    }
}

impl std::error::Error for RejectReason {}

/// 可用空间 × 0.9 的会话预算。
pub fn disk_budget(available_bytes: u64) -> u64 {
    ((u128::from(available_bytes) * u128::from(DISK_BUDGET_PERCENT)) / 100) as u64
}

/// `/offer` 准入：返回通过的总字节数，或拒绝原因。
pub fn admit(
    active_sessions: usize,
    files: &[u64],
    available_bytes: u64,
) -> Result<u64, RejectReason> {
    if active_sessions >= MAX_SESSIONS {
        return Err(RejectReason::TooManySessions {
            active: active_sessions,
            limit: MAX_SESSIONS,
        });
    }
    if files.len() > MAX_SESSION_FILES {
        return Err(RejectReason::TooManyFiles {
            count: files.len(),
            limit: MAX_SESSION_FILES,
        });
    }
    let mut total: u64 = 0;
    for size in files {
        if *size > MAX_FILE_BYTES {
            return Err(RejectReason::FileTooLarge {
                size: *size,
                limit: MAX_FILE_BYTES,
            });
        }
        total = total.saturating_add(*size);
    }
    if total > disk_budget(available_bytes) {
        return Err(RejectReason::DiskFull {
            needed: total,
            available: available_bytes,
        });
    }
    Ok(total)
}

/// 扫码直传准入：并发 token ≤ 5、单文件 ≤ 2 GiB。
pub fn admit_scan(active_tokens: usize, size: u64) -> Result<(), RejectReason> {
    if active_tokens >= MAX_SCAN_TOKENS {
        return Err(RejectReason::TooManyScanTokens {
            active: active_tokens,
            limit: MAX_SCAN_TOKENS,
        });
    }
    if size > SCAN_MAX_FILE_BYTES {
        return Err(RejectReason::ScanTooLarge {
            size,
            limit: SCAN_MAX_FILE_BYTES,
        });
    }
    Ok(())
}

/// 同时上传 ≤ 4。
pub fn admit_upload(active_uploads: usize) -> Result<(), RejectReason> {
    if active_uploads >= MAX_CONCURRENT_UPLOADS {
        return Err(RejectReason::TooManyUploads {
            active: active_uploads,
            limit: MAX_CONCURRENT_UPLOADS,
        });
    }
    Ok(())
}

/// 邻居表 ≤ 64。
pub fn admit_neighbor(active: usize) -> Result<(), RejectReason> {
    if active >= MAX_NEIGHBORS {
        return Err(RejectReason::NeighborTableFull {
            active,
            limit: MAX_NEIGHBORS,
        });
    }
    Ok(())
}

/// UDP 报文 ≤ 4 KiB。
pub fn admit_datagram(size: usize) -> Result<(), RejectReason> {
    if size > crate::transfer::protocol::MAX_UDP_PAYLOAD_BYTES {
        return Err(RejectReason::PayloadTooLarge {
            size,
            limit: crate::transfer::protocol::MAX_UDP_PAYLOAD_BYTES,
        });
    }
    Ok(())
}

#[cfg(test)]
#[path = "tests/limits.rs"]
mod tests;
