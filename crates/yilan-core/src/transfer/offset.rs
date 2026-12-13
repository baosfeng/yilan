//! 续传 offset 三件套：`validate_offset` / `resumable_offset` / `retry_offset`。
//!
//! 契约 §2.5 冻结：`offset` 必须等于接收端 `.part` 当前字节数（0 视为从头重传，允许覆盖）；
//! 不等于且不为 0 → 4003，不截断、不猜测；发送端重试先取服务端 `accepted[].offset`，绝不归零。

use crate::transfer::protocol::ErrorCode;

/// offset 判定失败；全部映射 4003（含「未收完」这一类）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OffsetError {
    /// 客户端 offset 与 `.part` 大小不一致，且不为 0。
    Mismatch { client: u64, part_len: u64 },
    /// `.part` 已超过声明总大小。
    PartLargerThanExpected { part_len: u64, expected: u64 },
    /// 上传字节数没到声明大小，保留 `.part`。
    Incomplete { received: u64, expected: u64 },
}

impl OffsetError {
    pub fn code(self) -> ErrorCode {
        ErrorCode::OffsetMismatch
    }

    pub fn message(self) -> String {
        match self {
            Self::Mismatch { client, part_len } => {
                format!("offset 与已收字节不匹配：客户端 {client}，本地 {part_len}")
            }
            Self::PartLargerThanExpected { part_len, expected } => {
                format!(".part 已超出声明大小：本地 {part_len}，声明 {expected}")
            }
            Self::Incomplete { received, expected } => {
                format!("上传未完成：已收 {received}，声明 {expected}")
            }
        }
    }
}

impl std::fmt::Display for OffsetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message())
    }
}

impl std::error::Error for OffsetError {}

/// 校验 `/upload` 的 `offset`：0 = 从头重传（允许覆盖），等于 `.part` 才续，其余 4003。
pub fn validate_offset(client: u64, part_len: u64) -> Result<u64, OffsetError> {
    if client == part_len {
        return Ok(client);
    }
    if client == 0 {
        return Ok(0);
    }
    Err(OffsetError::Mismatch { client, part_len })
}

/// 续传起点：`.part` 大小，且必须 `0 < size <= 预计大小`，否则归零。
pub fn resumable_offset(part_len: u64, expected: u64) -> u64 {
    if part_len > 0 && part_len <= expected {
        part_len
    } else {
        0
    }
}

/// 重试起点：服务端 `accepted[].offset` 优先；不合法时退回本地 `.part`，不归零。
pub fn retry_offset(server_offset: Option<u64>, part_len: u64, expected: u64) -> u64 {
    match server_offset {
        Some(offset) if offset > 0 && offset <= expected => offset,
        _ => resumable_offset(part_len, expected),
    }
}

/// 收完判定：等于声明大小才算完整；超出/不足都报错（超出时不得保留 `.part`）。
pub fn finish_check(received: u64, expected: u64) -> Result<(), OffsetError> {
    if received == expected {
        return Ok(());
    }
    if received > expected {
        return Err(OffsetError::PartLargerThanExpected {
            part_len: received,
            expected,
        });
    }
    Err(OffsetError::Incomplete { received, expected })
}

#[cfg(test)]
#[path = "tests/offset.rs"]
mod tests;
