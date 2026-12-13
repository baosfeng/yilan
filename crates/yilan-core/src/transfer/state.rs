//! 会话状态机：迁移合法性只在这一处判定，非法迁移返回错误而非静默。
//!
//! 契约 §4 冻结点①：`transition(from, event) -> Result<State, TransitionError>`。
//! 主链路：Pending → Offering → AwaitingConfirm → Transferring → Verifying → Completed。

use serde::{Deserialize, Serialize};

/// 会话方向：发送 / 接收。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    Send,
    Receive,
}

impl Direction {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Send => "send",
            Self::Receive => "receive",
        }
    }
}

/// 会话状态（契约 §4 的 8 态）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TransferState {
    Pending,
    Offering,
    AwaitingConfirm,
    Transferring,
    Verifying,
    Completed,
    Failed,
    Cancelled,
}

impl TransferState {
    pub const ALL: [TransferState; 8] = [
        Self::Pending,
        Self::Offering,
        Self::AwaitingConfirm,
        Self::Transferring,
        Self::Verifying,
        Self::Completed,
        Self::Failed,
        Self::Cancelled,
    ];

    /// 终结态：不再接受任何事件。
    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Failed | Self::Cancelled)
    }

    pub fn is_active(self) -> bool {
        !self.is_terminal()
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Offering => "offering",
            Self::AwaitingConfirm => "awaitingConfirm",
            Self::Transferring => "transferring",
            Self::Verifying => "verifying",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }
}

/// 驱动状态迁移的事件。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TransferEvent {
    /// 已提交 `/offer`。
    Offer,
    /// 收到 `pending`，进入等待用户确认。
    Await,
    /// 收到 `approved`。
    Accept,
    /// 字节流收完（进 sha256 校验）。
    FinishUpload,
    /// sha256 通过。
    Verify,
    /// 用户拒绝（4006）。
    Deny,
    /// 传输/校验失败、确认超时、磁盘不足。
    Fail,
    /// 任一方取消。
    Cancel,
}

impl TransferEvent {
    pub const ALL: [TransferEvent; 8] = [
        Self::Offer,
        Self::Await,
        Self::Accept,
        Self::FinishUpload,
        Self::Verify,
        Self::Deny,
        Self::Fail,
        Self::Cancel,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Offer => "offer",
            Self::Await => "await",
            Self::Accept => "accept",
            Self::FinishUpload => "finishUpload",
            Self::Verify => "verify",
            Self::Deny => "deny",
            Self::Fail => "fail",
            Self::Cancel => "cancel",
        }
    }
}

/// 非法迁移：`from` 态不接受 `event`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TransitionError {
    pub from: TransferState,
    pub event: TransferEvent,
}

impl std::fmt::Display for TransitionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "会话状态 {} 不接受事件 {}",
            self.from.as_str(),
            self.event.as_str()
        )
    }
}

impl std::error::Error for TransitionError {}

/// 唯一迁移入口：非法迁移返回 `TransitionError`，绝不静默成功。
pub fn transition(
    from: TransferState,
    event: TransferEvent,
) -> Result<TransferState, TransitionError> {
    let next = match (from, event) {
        (TransferState::Pending, TransferEvent::Offer) => TransferState::Offering,
        (TransferState::Offering, TransferEvent::Await) => TransferState::AwaitingConfirm,
        (TransferState::Offering, TransferEvent::Accept) => TransferState::Transferring,
        (TransferState::AwaitingConfirm, TransferEvent::Accept) => TransferState::Transferring,
        (TransferState::Transferring, TransferEvent::FinishUpload) => TransferState::Verifying,
        (TransferState::Verifying, TransferEvent::Verify) => TransferState::Completed,
        (TransferState::Offering | TransferState::AwaitingConfirm, TransferEvent::Deny) => {
            TransferState::Failed
        }
        (state, TransferEvent::Fail) if state.is_active() => TransferState::Failed,
        (state, TransferEvent::Cancel) if state.is_active() => TransferState::Cancelled,
        _ => return Err(TransitionError { from, event }),
    };
    Ok(next)
}

#[cfg(test)]
#[path = "tests/state.rs"]
mod tests;
