//! 放行策略单测：三条 OR 的 8 组全组合、窗口边界 59:59/60:00、阈值 0 永不命中。

use super::*;

const T0: i64 = 1_760_000_000_000;

#[test]
fn eight_or_combinations_hit_the_right_reason() {
    // (paired, window, threshold) → (accepted, reason)
    let cases = [
        ((true, true, true), (true, AcceptReason::Paired)),
        ((true, true, false), (true, AcceptReason::Paired)),
        ((true, false, true), (true, AcceptReason::Paired)),
        ((true, false, false), (true, AcceptReason::Paired)),
        ((false, true, true), (true, AcceptReason::AutoWindow)),
        ((false, true, false), (true, AcceptReason::AutoWindow)),
        ((false, false, true), (true, AcceptReason::SizeThreshold)),
        ((false, false, false), (false, AcceptReason::RequiresPin)),
    ];
    for ((paired, window, threshold), (accepted, reason)) in cases {
        let verdict = decide(paired, window, threshold);
        assert_eq!(verdict.accepted, accepted, "{paired}/{window}/{threshold}");
        assert_eq!(verdict.reason, reason, "{paired}/{window}/{threshold}");
        assert_eq!(verdict.requires_pin(), !accepted);
    }
}

#[test]
fn window_boundary_is_exclusive_at_full_minute() {
    let start = T0;
    assert!(window_open(start, start, 1, true));
    assert!(window_open(start + 59_999, start, 1, true));
    assert!(!window_open(start + 60_000, start, 1, true));
    assert_eq!(window_remaining_secs(start + 59_999, start, 1, true), 1);
    assert_eq!(window_remaining_secs(start + 60_000, start, 1, true), 0);
}

#[test]
fn window_respects_enabled_flag_and_default_span() {
    let start = T0;
    assert!(!window_open(start + 1_000, start, 10, false));
    assert!(!window_open(start + 1_000, start, 0, true));
    assert!(window_open(start + 9 * 60_000, start, 10, true));
    assert!(!window_open(start + 10 * 60_000, start, 10, true));
    assert!(window_open(start - 5_000, start, 10, true));
}

#[test]
fn threshold_zero_never_matches() {
    assert!(!within_threshold(0, 0, true));
    assert!(!within_threshold(1, 0, true));
    assert!(!within_threshold(10 * MB, 0, true));
    assert!(!within_threshold(1, 10, false));
}

#[test]
fn threshold_uses_mib_boundary() {
    assert!(within_threshold(9 * MB, 10, true));
    assert!(within_threshold(10 * MB, 10, true));
    assert!(!within_threshold(11 * MB, 10, true));
    assert!(!within_threshold(0, 0, false));
}

#[test]
fn defaults_are_pin_required() {
    let verdict = decide(
        false,
        window_open(T0, T0, DEFAULT_AUTO_WINDOW_MINUTES, false),
        within_threshold(1, DEFAULT_SIZE_THRESHOLD_MB, true),
    );
    assert!(!verdict.accepted);
    assert_eq!(verdict.reason, AcceptReason::RequiresPin);
}

#[test]
fn window_minutes_normalize_to_allowed_set() {
    for minutes in [1_u32, 6, 7, 15, 60] {
        assert_eq!(
            normalize_window_minutes(minutes),
            DEFAULT_AUTO_WINDOW_MINUTES
        );
    }
    for minutes in AUTO_WINDOW_MINUTES {
        assert_eq!(normalize_window_minutes(minutes), minutes);
    }
}

#[test]
fn remaining_secs_rounds_up_and_never_negative() {
    assert_eq!(window_remaining_secs(T0, T0, 1, true), 60);
    assert_eq!(window_remaining_secs(T0 + 30_500, T0, 1, true), 30);
    assert_eq!(window_remaining_secs(T0 + 120_000, T0, 1, true), 0);
    assert_eq!(window_remaining_secs(T0, T0, 10, false), 0);
}

#[test]
fn acceptance_serde_labels_are_camel_case() {
    assert_eq!(
        serde_json::to_string(&AcceptReason::AutoWindow).unwrap(),
        "\"autoWindow\""
    );
    assert_eq!(AcceptReason::RequiresPin.as_str(), "requiresPin");
}
