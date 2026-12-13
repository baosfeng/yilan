//! 存活单测：14.9s / 15s / 59.9s / 60s 边界。

use super::*;

const T0: i64 = 1_760_000_000_000;

#[test]
fn offline_boundary_is_fifteen_seconds() {
    assert_eq!(evaluate(T0, T0), Liveness::Online);
    assert_eq!(evaluate(T0, T0 + 14_999), Liveness::Online);
    assert_eq!(evaluate(T0, T0 + 15_000), Liveness::Offline);
    assert_eq!(evaluate(T0, T0 + 59_999), Liveness::Offline);
}

#[test]
fn removed_boundary_is_sixty_seconds() {
    assert_eq!(evaluate(T0, T0 + 60_000), Liveness::Removed);
    assert_eq!(evaluate(T0, T0 + 600_000), Liveness::Removed);
    assert!(!Liveness::Removed.is_online());
}

#[test]
fn clock_skew_is_treated_as_online() {
    assert_eq!(evaluate(T0, T0 - 5_000), Liveness::Online);
    assert_eq!(Liveness::Online.as_str(), "online");
}
