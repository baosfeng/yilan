//! 领域模型单测：进度口径、会话迁移、设备上下线刷新。

use super::*;

const T0: i64 = 1_760_000_000_000;

#[test]
fn file_progress_and_remaining() {
    let mut file = TransferFile::new("f1", "a.bin", 1_000);
    assert_eq!(file.progress(), 0.0);
    assert_eq!(file.remaining(), 1_000);
    file.transferred = 250;
    assert!((file.progress() - 0.25).abs() < f64::EPSILON);
    assert!(!file.is_complete());
    file.transferred = 1_000;
    assert_eq!(file.progress(), 1.0);
    assert!(file.is_complete());
    assert_eq!(TransferFile::new("f2", "empty", 0).progress(), 1.0);
}

#[test]
fn session_totals_and_progress() {
    let mut session = TransferSession::new("s1", Direction::Send, "mac-3b1e", T0);
    session.files.push(TransferFile::new("f1", "a", 300));
    session.files.push(TransferFile::new("f2", "b", 700));
    assert_eq!(session.total_bytes(), 1_000);
    assert_eq!(session.transferred_bytes(), 0);
    session.files[0].transferred = 300;
    session.files[1].transferred = 200;
    assert!((session.progress() - 0.5).abs() < f64::EPSILON);
    let empty = TransferSession::new("s2", Direction::Receive, "mac-x", T0);
    assert_eq!(empty.progress(), 1.0);
}

#[test]
fn session_apply_uses_single_transition_entry() {
    let mut session = TransferSession::new("s1", Direction::Send, "mac-3b1e", T0);
    assert_eq!(
        session.apply(TransferEvent::Offer),
        Ok(TransferState::Offering)
    );
    assert_eq!(
        session.apply(TransferEvent::Await),
        Ok(TransferState::AwaitingConfirm)
    );
    assert!(session.apply(TransferEvent::Verify).is_err());
    assert_eq!(session.state, TransferState::AwaitingConfirm);
    assert_eq!(
        session.apply(TransferEvent::Cancel),
        Ok(TransferState::Cancelled)
    );
}

#[test]
fn device_refresh_tracks_liveness() {
    let mut device = RemoteDevice {
        device_id: "mac-3b1e".to_string(),
        alias: "MacBook".to_string(),
        device_type: "mac".to_string(),
        ip: "192.168.1.23".to_string(),
        port: 53319,
        app_version: "1.0.0".to_string(),
        last_seen_at: T0,
        is_paired: true,
        is_online: true,
    };
    assert_eq!(device.refresh(T0 + 14_000), Liveness::Online);
    assert!(device.is_online);
    assert_eq!(device.refresh(T0 + 20_000), Liveness::Offline);
    assert!(!device.is_online);
    assert_eq!(device.refresh(T0 + 61_000), Liveness::Removed);
}
