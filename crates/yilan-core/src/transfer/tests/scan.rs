//! 扫码单测：32 hex、10 分钟边界、4001、5 并发、2 GiB、200 字节截断。

use super::*;

const T0: i64 = 1_760_000_000_000;

fn issued() -> ScanToken {
    ScanToken::issue([0x5a; SCAN_TOKEN_BYTES], T0)
}

#[test]
fn token_is_thirty_two_hex_and_lives_ten_minutes() {
    let token = issued();
    assert_eq!(token.token.len(), 32);
    assert!(is_valid_scan_token(&token.token));
    assert_eq!(token.expires_at, T0 + SCAN_TTL_MS);
    assert_eq!(issued(), token);
    assert!(!is_valid_scan_token("abc"));
    assert!(!is_valid_scan_token(&"z".repeat(32)));
}

#[test]
fn token_is_valid_until_the_ten_minute_edge() {
    let token = issued();
    assert_eq!(token.validate(&token.token, T0), Ok(()));
    assert_eq!(token.validate(&token.token, T0 + SCAN_TTL_MS - 1), Ok(()));
    assert_eq!(
        token.validate(&token.token, T0 + SCAN_TTL_MS),
        Err(ErrorCode::Unauthorized)
    );
    assert_eq!(
        token.validate(&token.token, T0 + SCAN_TTL_MS + 1),
        Err(ErrorCode::Unauthorized)
    );
    assert_eq!(token.remaining_secs(T0), 600);
    assert_eq!(token.remaining_secs(T0 + SCAN_TTL_MS), 0);
}

#[test]
fn wrong_or_malformed_token_is_4001() {
    let token = issued();
    let other = ScanToken::issue([0x5b; SCAN_TOKEN_BYTES], T0);
    assert_eq!(
        token.validate(&other.token, T0),
        Err(ErrorCode::Unauthorized)
    );
    assert_eq!(token.validate("", T0), Err(ErrorCode::Unauthorized));
    assert_eq!(
        token.validate(&token.token.to_uppercase(), T0),
        Err(ErrorCode::Unauthorized)
    );
    assert_eq!(token.validate("deadbeef", T0).unwrap_err().code(), 4001);
}

#[test]
fn scan_name_truncates_to_two_hundred_bytes_keeping_extension() {
    let raw = format!("{}.txt", "中".repeat(200));
    let name = scan_name(&raw);
    assert!(name.len() <= SCAN_NAME_MAX_BYTES, "{}", name.len());
    assert!(name.ends_with(".txt"));
    assert!(name.is_char_boundary(name.len()));
    assert_eq!(scan_name("报表.xlsx"), "报表.xlsx");
    assert_eq!(scan_name("../evil.exe"), "evil.exe");
}

#[test]
fn five_tokens_are_allowed_and_sixth_is_rejected() {
    assert_eq!(admit_scan_token(0), Ok(()));
    assert_eq!(admit_scan_token(MAX_SCAN_TOKENS - 1), Ok(()));
    assert_eq!(
        admit_scan_token(MAX_SCAN_TOKENS),
        Err(RejectReason::TooManyScanTokens {
            active: 5,
            limit: 5
        })
    );
}

#[test]
fn scan_size_cap_is_two_gib_and_maps_to_4008() {
    assert_eq!(admit_scan_size(SCAN_MAX_BYTES), Ok(()));
    assert_eq!(
        admit_scan_size(SCAN_MAX_BYTES + 1),
        Err(RejectReason::ScanTooLarge {
            size: SCAN_MAX_BYTES + 1,
            limit: SCAN_MAX_BYTES
        })
    );
    assert_eq!(
        admit_scan_request(0, SCAN_MAX_BYTES + 1)
            .unwrap_err()
            .code()
            .code(),
        4008
    );
    assert!(admit_scan_request(MAX_SCAN_TOKENS, 1).is_err());
}
