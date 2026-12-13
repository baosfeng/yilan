//! 历史单测：只记终结态、90 天保留、200 条上限、最近 3 条。

use super::*;

const DAY: i64 = 86_400_000;
const T0: i64 = 1_760_000_000_000;

fn record(id: &str, finished_at: i64) -> TransferRecord {
    TransferRecord {
        id: id.to_string(),
        direction: Direction::Receive,
        peer_device_id: "mac-3b1e".to_string(),
        peer_alias: "MacBook".to_string(),
        files: 2,
        state: TransferState::Completed,
        bytes: 1_024,
        created_at: finished_at - 1_000,
        finished_at,
    }
}

#[test]
fn only_terminal_states_are_recordable() {
    assert!(is_recordable(TransferState::Completed));
    assert!(is_recordable(TransferState::Failed));
    assert!(is_recordable(TransferState::Cancelled));
    for state in [
        TransferState::Pending,
        TransferState::Offering,
        TransferState::AwaitingConfirm,
        TransferState::Transferring,
        TransferState::Verifying,
    ] {
        assert!(!is_recordable(state), "{state:?}");
    }
}

#[test]
fn prune_drops_expired_before_trimming_to_limit() {
    let mut records = vec![
        record("old", T0 - 100 * DAY),
        record("recent", T0),
        record("yesterday", T0 - DAY),
    ];
    let removed = prune(&mut records, T0, HISTORY_LIMIT, HISTORY_RETENTION_DAYS);
    assert_eq!(removed, 1);
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].id, "recent");
    assert_eq!(records[1].id, "yesterday");
}

#[test]
fn prune_trims_to_limit_keeping_newest() {
    let mut records: Vec<TransferRecord> = (0..250)
        .map(|index| record(&format!("r{index}"), T0 + index))
        .collect();
    let removed = prune(
        &mut records,
        T0 + 1_000,
        HISTORY_LIMIT,
        HISTORY_RETENTION_DAYS,
    );
    assert_eq!(removed, 50);
    assert_eq!(records.len(), HISTORY_LIMIT);
    assert_eq!(records[0].id, "r249");
    assert_eq!(records[HISTORY_LIMIT - 1].id, "r50");
}

#[test]
fn recent_returns_three_newest() {
    let records: Vec<TransferRecord> = (0..5)
        .map(|index| record(&format!("r{index}"), T0 + index))
        .collect();
    let top = recent(&records, 3);
    assert_eq!(top.len(), 3);
    assert_eq!(top[0].id, "r4");
    assert_eq!(top[2].id, "r2");
}
