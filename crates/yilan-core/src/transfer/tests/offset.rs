//! offset 三件套单测：0 覆盖、中间偏移 4003、`.part` 超限归零、服务端优先。

use super::*;

#[test]
fn zero_offset_always_overwrites() {
    assert_eq!(validate_offset(0, 0), Ok(0));
    assert_eq!(validate_offset(0, 100), Ok(0));
    assert_eq!(validate_offset(0, 4_123_456), Ok(0));
}

#[test]
fn matching_offset_is_accepted() {
    assert_eq!(validate_offset(100, 100), Ok(100));
    assert_eq!(validate_offset(0, 0), Ok(0));
}

#[test]
fn gap_offset_is_4003_without_truncating() {
    assert_eq!(
        validate_offset(50, 100),
        Err(OffsetError::Mismatch {
            client: 50,
            part_len: 100
        })
    );
    assert_eq!(
        OffsetError::Mismatch {
            client: 50,
            part_len: 100
        }
        .code()
        .code(),
        4003
    );
    assert_eq!(
        validate_offset(150, 100),
        Err(OffsetError::Mismatch {
            client: 150,
            part_len: 100
        })
    );
}

#[test]
fn resumable_offset_zeroes_out_of_range() {
    assert_eq!(resumable_offset(100, 1_000), 100);
    assert_eq!(resumable_offset(1_000, 1_000), 1_000);
    assert_eq!(resumable_offset(0, 1_000), 0);
    assert_eq!(resumable_offset(1_001, 1_000), 0);
}

#[test]
fn retry_prefers_server_offset_and_never_zeroes() {
    assert_eq!(retry_offset(Some(300), 500, 1_000), 300);
    assert_eq!(retry_offset(Some(0), 500, 1_000), 500);
    assert_eq!(retry_offset(Some(2_000), 500, 1_000), 500);
    assert_eq!(retry_offset(None, 500, 1_000), 500);
    assert_eq!(retry_offset(None, 0, 1_000), 0);
    assert_eq!(retry_offset(Some(500), 500, 1_000), 500);
}

#[test]
fn finish_check_reports_incomplete_and_oversize() {
    assert_eq!(finish_check(1_000, 1_000), Ok(()));
    assert_eq!(
        finish_check(900, 1_000),
        Err(OffsetError::Incomplete {
            received: 900,
            expected: 1_000
        })
    );
    assert_eq!(
        finish_check(1_001, 1_000),
        Err(OffsetError::PartLargerThanExpected {
            part_len: 1_001,
            expected: 1_000
        })
    );
    assert_eq!(
        OffsetError::Incomplete {
            received: 1,
            expected: 2
        }
        .code(),
        ErrorCode::OffsetMismatch
    );
}
