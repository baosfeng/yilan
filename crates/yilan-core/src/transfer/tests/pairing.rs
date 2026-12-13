//! 配对单测：PIN 形状、pairingKey 32 字节/64 hex、5 次错误锁 5 分钟、窗口/成功重置。

use super::*;

const T0: i64 = 1_760_000_000_000;

#[test]
fn pin_is_four_digits_and_deterministic() {
    for seed in 0..64_u64 {
        let pin = pin_from_seed(seed);
        assert_eq!(pin.len(), PIN_LEN);
        assert!(is_valid_pin(&pin), "{pin}");
        assert_eq!(pin, pin_from_seed(seed));
    }
    assert!(pin_from_seed(0).bytes().all(|byte| byte.is_ascii_digit()));
    assert_ne!(pin_from_seed_index(7, 0), pin_from_seed_index(7, 1));
}

#[test]
fn pin_validation_rejects_wrong_shape() {
    assert!(is_valid_pin("0000"));
    assert!(is_valid_pin("9999"));
    assert!(!is_valid_pin("123"));
    assert!(!is_valid_pin("12345"));
    assert!(!is_valid_pin("12a4"));
    assert!(!is_valid_pin(" 123"));
    assert!(!is_valid_pin("４２１"));
}

#[test]
fn pairing_key_is_32_bytes_64_hex() {
    let key = [0xAB_u8; PAIRING_KEY_BYTES];
    let encoded = pairing_key_hex(&key);
    assert_eq!(encoded.len(), 64);
    assert!(encoded.starts_with("abab"));
    assert_eq!(parse_pairing_key(&encoded).unwrap(), key);
    assert_eq!(parse_pairing_key(&encoded.to_uppercase()).unwrap(), key);
}

#[test]
fn pairing_key_rejects_bad_length_and_chars() {
    assert_eq!(
        parse_pairing_key(&"a".repeat(63)),
        Err(PairingKeyError::InvalidLength(63))
    );
    assert_eq!(
        parse_pairing_key(&"a".repeat(65)),
        Err(PairingKeyError::InvalidLength(65))
    );
    let mut bad = "a".repeat(64);
    bad.replace_range(1..2, "z");
    assert_eq!(parse_pairing_key(&bad), Err(PairingKeyError::NotHex));
}

#[test]
fn four_failures_do_not_lock_but_fifth_does() {
    let mut limiter = PinLimiter::new();
    for attempt in 1..MAX_PIN_FAILURES {
        assert_eq!(
            limiter.record_failure(T0 + i64::from(attempt) * 1_000),
            PinVerdict::Rejected
        );
        assert!(limiter.can_issue(T0));
    }
    assert_eq!(limiter.record_failure(T0 + 5_000), PinVerdict::Locked);
    assert!(!limiter.can_issue(T0 + 5_000));
    assert_eq!(limiter.lock_remaining_ms(T0 + 5_000), PIN_LOCKOUT_MS);
}

#[test]
fn sixth_failure_and_issue_are_blocked_for_five_minutes() {
    let mut limiter = PinLimiter::new();
    for _ in 0..MAX_PIN_FAILURES {
        limiter.record_failure(T0);
    }
    assert_eq!(limiter.record_failure(T0 + 1_000), PinVerdict::Locked);
    assert!(!limiter.can_issue(T0 + PIN_LOCKOUT_MS - 1));
    assert!(limiter.can_issue(T0 + PIN_LOCKOUT_MS));
    assert_eq!(limiter.lock_remaining_ms(T0 + PIN_LOCKOUT_MS), 0);
}

#[test]
fn failures_outside_sixty_second_window_reset() {
    let mut limiter = PinLimiter::new();
    for index in 0..4 {
        limiter.record_failure(T0 + i64::from(index));
    }
    assert_eq!(limiter.failures(), 4);
    // 距首次错误满 60s：窗口重开，计数从 1 开始。
    assert_eq!(
        limiter.record_failure(T0 + PIN_FAILURE_WINDOW_MS),
        PinVerdict::Rejected
    );
    assert_eq!(limiter.failures(), 1);
    assert!(limiter.can_issue(T0 + PIN_FAILURE_WINDOW_MS));
}

#[test]
fn success_resets_the_counter() {
    let mut limiter = PinLimiter::new();
    for _ in 0..4 {
        limiter.record_failure(T0);
    }
    limiter.record_success();
    assert_eq!(limiter.failures(), 0);
    for _ in 0..4 {
        assert_eq!(limiter.record_failure(T0 + 1_000), PinVerdict::Rejected);
    }
    assert!(limiter.can_issue(T0 + 1_000));
}
