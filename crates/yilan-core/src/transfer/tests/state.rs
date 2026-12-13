//! 状态机单测：主链路 6 态前进、终结态拒绝一切事件、非法迁移报错。

use super::*;

#[test]
fn main_chain_walks_all_six_states() {
    let mut state = TransferState::Pending;
    for (event, expected) in [
        (TransferEvent::Offer, TransferState::Offering),
        (TransferEvent::Await, TransferState::AwaitingConfirm),
        (TransferEvent::Accept, TransferState::Transferring),
        (TransferEvent::FinishUpload, TransferState::Verifying),
        (TransferEvent::Verify, TransferState::Completed),
    ] {
        state = transition(state, event).unwrap();
        assert_eq!(state, expected);
    }
    assert!(state.is_terminal());
}

#[test]
fn terminal_states_reject_every_event() {
    for terminal in [
        TransferState::Completed,
        TransferState::Failed,
        TransferState::Cancelled,
    ] {
        for event in TransferEvent::ALL {
            assert_eq!(
                transition(terminal, event),
                Err(TransitionError {
                    from: terminal,
                    event
                }),
                "{terminal:?} 不应接受 {event:?}"
            );
        }
    }
}

#[test]
fn illegal_forward_jumps_are_rejected() {
    assert!(transition(TransferState::Completed, TransferEvent::Accept).is_err());
    assert!(transition(TransferState::Pending, TransferEvent::Accept).is_err());
    assert!(transition(TransferState::Pending, TransferEvent::Verify).is_err());
    assert!(transition(TransferState::Transferring, TransferEvent::Verify).is_err());
    assert!(transition(TransferState::Verifying, TransferEvent::FinishUpload).is_err());
    assert!(transition(TransferState::AwaitingConfirm, TransferEvent::Offer).is_err());
}

#[test]
fn cancel_and_fail_work_from_every_active_state() {
    for state in TransferState::ALL {
        if state.is_terminal() {
            continue;
        }
        assert_eq!(
            transition(state, TransferEvent::Cancel),
            Ok(TransferState::Cancelled)
        );
        assert_eq!(
            transition(state, TransferEvent::Fail),
            Ok(TransferState::Failed)
        );
    }
}

#[test]
fn deny_maps_to_failed_only_before_transfer() {
    assert_eq!(
        transition(TransferState::AwaitingConfirm, TransferEvent::Deny),
        Ok(TransferState::Failed)
    );
    assert_eq!(
        transition(TransferState::Transferring, TransferEvent::Deny),
        Err(TransitionError {
            from: TransferState::Transferring,
            event: TransferEvent::Deny
        })
    );
}

#[test]
fn state_labels_and_serde_are_camel_case() {
    assert_eq!(TransferState::AwaitingConfirm.as_str(), "awaitingConfirm");
    assert_eq!(
        serde_json::to_string(&TransferState::AwaitingConfirm).unwrap(),
        "\"awaitingConfirm\""
    );
    assert_eq!(TransferEvent::FinishUpload.as_str(), "finishUpload");
    assert_eq!(Direction::Receive.as_str(), "receive");
    assert_eq!(
        TransferState::ALL
            .iter()
            .filter(|state| state.is_active())
            .count(),
        5
    );
}
