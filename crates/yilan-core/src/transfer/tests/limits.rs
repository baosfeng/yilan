//! 上限单测：16 GiB 单文件、200 文件、0.9 磁盘预算、2 GiB 扫码、并发闸门。

use super::*;

#[test]
fn single_file_cap_is_sixteen_gib() {
    assert_eq!(admit(0, &[MAX_FILE_BYTES], u64::MAX), Ok(MAX_FILE_BYTES));
    assert_eq!(
        admit(0, &[MAX_FILE_BYTES + 1], u64::MAX),
        Err(RejectReason::FileTooLarge {
            size: MAX_FILE_BYTES + 1,
            limit: MAX_FILE_BYTES
        })
    );
    assert_eq!(
        admit(0, &[20 * GIB], u64::MAX).unwrap_err().code().code(),
        4000
    );
}

#[test]
fn session_file_count_cap_is_two_hundred() {
    let ok = vec![1_u64; MAX_SESSION_FILES];
    assert_eq!(admit(0, &ok, u64::MAX), Ok(200));
    let too_many = vec![1_u64; MAX_SESSION_FILES + 1];
    assert_eq!(
        admit(0, &too_many, u64::MAX),
        Err(RejectReason::TooManyFiles {
            count: 201,
            limit: 200
        })
    );
    assert_eq!(admit(0, &[], u64::MAX), Ok(0));
}

#[test]
fn disk_budget_is_ninety_percent() {
    assert_eq!(disk_budget(1_000), 900);
    assert_eq!(disk_budget(0), 0);
    assert_eq!(admit(0, &[900], 1_000), Ok(900));
    assert_eq!(
        admit(0, &[901], 1_000),
        Err(RejectReason::DiskFull {
            needed: 901,
            available: 1_000
        })
    );
    assert_eq!(
        RejectReason::DiskFull {
            needed: 1,
            available: 0
        }
        .code()
        .code(),
        4004
    );
}

#[test]
fn ninth_session_is_rejected_not_queued() {
    assert!(admit(MAX_SESSIONS - 1, &[1], u64::MAX).is_ok());
    assert_eq!(
        admit(MAX_SESSIONS, &[1], u64::MAX),
        Err(RejectReason::TooManySessions {
            active: 8,
            limit: 8
        })
    );
}

#[test]
fn scan_caps_are_two_gib_and_five_tokens() {
    assert_eq!(admit_scan(0, SCAN_MAX_FILE_BYTES), Ok(()));
    assert_eq!(
        admit_scan(0, SCAN_MAX_FILE_BYTES + 1),
        Err(RejectReason::ScanTooLarge {
            size: SCAN_MAX_FILE_BYTES + 1,
            limit: SCAN_MAX_FILE_BYTES
        })
    );
    assert_eq!(
        RejectReason::ScanTooLarge { size: 1, limit: 1 }
            .code()
            .code(),
        4008
    );
    assert!(admit_scan(MAX_SCAN_TOKENS - 1, 1).is_ok());
    assert_eq!(
        admit_scan(MAX_SCAN_TOKENS, 1),
        Err(RejectReason::TooManyScanTokens {
            active: 5,
            limit: 5
        })
    );
}

#[test]
fn upload_neighbor_and_datagram_gates() {
    assert!(admit_upload(3).is_ok());
    assert!(admit_upload(4).is_err());
    assert!(admit_neighbor(63).is_ok());
    assert!(admit_neighbor(64).is_err());
    assert!(admit_datagram(4096).is_ok());
    assert!(admit_datagram(4097).is_err());
}

#[test]
fn oversize_file_is_rejected_before_summing() {
    let files = [20 * GIB, 1];
    assert_eq!(admit(0, &files, u64::MAX).unwrap_err().code().code(), 4000);
}
