//! 领域模型：设备、文件、会话（契约 §4），不含平台类型。

use crate::transfer::liveness::{self, Liveness};
use crate::transfer::state::{
    transition, Direction, TransferEvent, TransferState, TransitionError,
};

/// 局域网内的一台设备。
#[derive(Clone, Debug, PartialEq)]
pub struct RemoteDevice {
    pub device_id: String,
    pub alias: String,
    pub device_type: String,
    pub ip: String,
    pub port: u16,
    pub app_version: String,
    pub last_seen_at: i64,
    pub is_paired: bool,
    pub is_online: bool,
}

impl RemoteDevice {
    /// 按当前时间刷新上下线；返回最新档位。
    pub fn refresh(&mut self, now_ms: i64) -> Liveness {
        let liveness = liveness::evaluate(self.last_seen_at, now_ms);
        self.is_online = liveness.is_online();
        liveness
    }
}

/// 会话里的一个文件（`offset` = 已收字节，`.part` 实际大小）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransferFile {
    pub file_id: String,
    pub name: String,
    pub size: u64,
    pub sha256: String,
    pub mime: Option<String>,
    pub offset: u64,
    pub transferred: u64,
}

impl TransferFile {
    pub fn new(file_id: impl Into<String>, name: impl Into<String>, size: u64) -> Self {
        Self {
            file_id: file_id.into(),
            name: name.into(),
            size,
            sha256: String::new(),
            mime: None,
            offset: 0,
            transferred: 0,
        }
    }

    pub fn remaining(&self) -> u64 {
        self.size.saturating_sub(self.transferred)
    }

    /// 进度 0.0…=1.0；0 字节文件视为完成。
    pub fn progress(&self) -> f64 {
        if self.size == 0 {
            return 1.0;
        }
        (self.transferred as f64 / self.size as f64).clamp(0.0, 1.0)
    }

    pub fn is_complete(&self) -> bool {
        self.transferred >= self.size
    }
}

/// 一次互传会话。
#[derive(Clone, Debug, PartialEq)]
pub struct TransferSession {
    pub id: String,
    pub direction: Direction,
    pub peer_device_id: String,
    pub token: String,
    pub files: Vec<TransferFile>,
    pub state: TransferState,
    pub created_at: i64,
}

impl TransferSession {
    pub fn new(
        id: impl Into<String>,
        direction: Direction,
        peer_device_id: impl Into<String>,
        created_at: i64,
    ) -> Self {
        Self {
            id: id.into(),
            direction,
            peer_device_id: peer_device_id.into(),
            token: String::new(),
            files: Vec::new(),
            state: TransferState::Pending,
            created_at,
        }
    }

    pub fn total_bytes(&self) -> u64 {
        self.files.iter().map(|file| file.size).sum()
    }

    pub fn transferred_bytes(&self) -> u64 {
        self.files.iter().map(|file| file.transferred).sum()
    }

    /// 0 文件会话视为完成度 1.0。
    pub fn progress(&self) -> f64 {
        let total = self.total_bytes();
        if total == 0 {
            return if self.files.is_empty() || self.files.iter().all(TransferFile::is_complete) {
                1.0
            } else {
                0.0
            };
        }
        (self.transferred_bytes() as f64 / total as f64).clamp(0.0, 1.0)
    }

    /// 走唯一迁移入口；非法迁移把会话留在原态并返回错误。
    pub fn apply(&mut self, event: TransferEvent) -> Result<TransferState, TransitionError> {
        let next = transition(self.state, event)?;
        self.state = next;
        Ok(next)
    }
}

#[cfg(test)]
#[path = "tests/model.rs"]
mod tests;
