//! 额度窗口的「均匀消耗线」（even pace）纯函数。
//!
//! 设窗口时长 `D`（秒）、重置时刻 `R`、当前时刻 `T`：
//! - 已过比例 = clamp((T - (R - D)) / D, 0, 1)
//! - 均匀线剩余比例 = 1 - 已过比例 = clamp((R - T) / D, 0, 1)
//! - 偏差 `deviation = expected_remaining - actual_remaining`：正 = 实际剩余低于均匀线 → 消耗超前
//! - `|deviation| < PACE_TOLERANCE` → OnPace（避免在均匀线附近抖动）
//!
//! 契约：`remaining` 必须是 0..=1 的有限数值；窗口缺失 / 时长 ≤ 0 / 无重置时刻 / 数值越界
//! 一律返回 `None`（UI 显示「—」，不伪造对照线）。

/// 判定「在均匀线上」的容差（比例，1 个百分点）。
pub const PACE_TOLERANCE: f64 = 0.01;

/// 当前消耗相对均匀线的位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaceState {
    /// 消耗超前（花得比均匀节奏快）。
    Ahead,
    /// 消耗落后（花得比均匀节奏慢）。
    Behind,
    /// 与均匀线持平（偏差在容差内）。
    OnPace,
}

impl PaceState {
    pub fn as_str(self) -> &'static str {
        match self {
            PaceState::Ahead => "ahead",
            PaceState::Behind => "behind",
            PaceState::OnPace => "on_pace",
        }
    }
}

/// 一次 pace 计算的结果。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pace {
    /// 均匀消耗线对应的剩余比例（0..1）。
    pub expected_remaining: f64,
    /// 实际剩余比例（0..1）。
    pub actual_remaining: f64,
    /// `expected_remaining - actual_remaining`；正 = 消耗超前。
    pub deviation: f64,
    pub state: PaceState,
}

impl Pace {
    /// 偏差百分点（正 = 超前）。
    pub fn deviation_points(&self) -> f64 {
        self.deviation * 100.0
    }

    pub fn is_ahead(&self) -> bool {
        self.state == PaceState::Ahead
    }
}

/// 用显式窗口字段计算 pace；任一必要字段缺失 / 越界 → `None`。
pub fn pace_at(
    remaining: Option<f64>,
    duration_secs: i64,
    resets_at_ms: Option<i64>,
    now_ms: i64,
) -> Option<Pace> {
    let actual = remaining.filter(|value| value.is_finite())?;
    if !(0.0..=1.0).contains(&actual) {
        return None;
    }
    let resets_at_ms = resets_at_ms?;
    if duration_secs <= 0 {
        return None;
    }
    let duration_ms = i128::from(duration_secs) * 1_000;
    let left_ms = i128::from(resets_at_ms) - i128::from(now_ms);
    let expected = (left_ms as f64 / duration_ms as f64).clamp(0.0, 1.0);
    let deviation = expected - actual;
    let state = if deviation >= PACE_TOLERANCE {
        PaceState::Ahead
    } else if deviation <= -PACE_TOLERANCE {
        PaceState::Behind
    } else {
        PaceState::OnPace
    };
    Some(Pace {
        expected_remaining: expected,
        actual_remaining: actual,
        deviation,
        state,
    })
}

/// 用窗口对象计算 pace；窗口缺失 → `None`。
pub fn pace_of(remaining: Option<f64>, window: Option<&QuotaWindow>, now_ms: i64) -> Option<Pace> {
    let window = window?;
    pace_at(
        remaining,
        window.duration_secs,
        Some(window.resets_at_ms),
        now_ms,
    )
}

use crate::billing::QuotaWindow;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::billing::WindowKind;

    const DURATION_MS: i64 = 5 * 3_600 * 1_000;
    const RESET_MS: i64 = 1_800_000_000_000;

    fn window() -> QuotaWindow {
        QuotaWindow::new(WindowKind::Session, 18_000, RESET_MS)
    }

    #[test]
    fn midway_expected_is_remaining_time_ratio() {
        let now = RESET_MS - DURATION_MS / 2;
        let pace = pace_of(Some(0.25), Some(&window()), now).unwrap();
        assert!((pace.expected_remaining - 0.5).abs() < 1e-9);
        assert!((pace.deviation - 0.25).abs() < 1e-9);
        assert_eq!(pace.state, PaceState::Ahead);
        assert!(pace.is_ahead());
        assert!((pace.deviation_points() - 25.0).abs() < 1e-9);
    }

    #[test]
    fn behind_and_on_pace() {
        let now = RESET_MS - DURATION_MS / 2;
        let behind = pace_of(Some(0.75), Some(&window()), now).unwrap();
        assert_eq!(behind.state, PaceState::Behind);
        assert!(behind.deviation < 0.0);
        let on = pace_of(Some(0.5), Some(&window()), now).unwrap();
        assert_eq!(on.state, PaceState::OnPace);
        // 容差内（0.5 ± <1pp）不算超前 / 落后。
        let inside = pace_of(Some(0.495), Some(&window()), now).unwrap();
        assert_eq!(inside.state, PaceState::OnPace);
        let outside = pace_of(Some(0.48), Some(&window()), now).unwrap();
        assert_eq!(outside.state, PaceState::Ahead);
    }

    #[test]
    fn window_just_started_expects_full_remaining() {
        let now = RESET_MS - DURATION_MS;
        let fresh = pace_of(Some(1.0), Some(&window()), now).unwrap();
        assert!((fresh.expected_remaining - 1.0).abs() < 1e-9);
        assert_eq!(fresh.state, PaceState::OnPace);
        // 刚开始就消耗了 10% → 超前。
        let used_early = pace_of(Some(0.9), Some(&window()), now).unwrap();
        assert_eq!(used_early.state, PaceState::Ahead);
        // 开始之前（时钟偏差）期望线钳在 100%。
        let before = pace_of(Some(1.0), Some(&window()), now - 60_000).unwrap();
        assert!((before.expected_remaining - 1.0).abs() < 1e-9);
    }

    #[test]
    fn window_ended_expects_zero_and_underuse_is_behind() {
        let at_reset = pace_of(Some(0.3), Some(&window()), RESET_MS).unwrap();
        assert_eq!(at_reset.expected_remaining, 0.0);
        assert_eq!(at_reset.state, PaceState::Behind);
        let after_reset = pace_of(Some(0.0), Some(&window()), RESET_MS + 60_000).unwrap();
        assert_eq!(after_reset.expected_remaining, 0.0);
        assert_eq!(after_reset.state, PaceState::OnPace);
    }

    #[test]
    fn missing_window_or_reset_is_unavailable() {
        let now = RESET_MS - DURATION_MS / 2;
        assert_eq!(pace_of(Some(0.5), None, now), None);
        assert_eq!(pace_at(Some(0.5), 18_000, None, now), None);
        assert_eq!(pace_at(Some(0.5), 0, Some(RESET_MS), now), None);
        assert_eq!(pace_at(Some(0.5), -1, Some(RESET_MS), now), None);
    }

    #[test]
    fn invalid_remaining_is_unavailable_not_clamped() {
        let now = RESET_MS - DURATION_MS / 2;
        for bad in [
            None,
            Some(f64::NAN),
            Some(f64::INFINITY),
            Some(1.01),
            Some(-0.01),
        ] {
            assert_eq!(pace_at(bad, 18_000, Some(RESET_MS), now), None, "{bad:?}");
        }
        // 边界 0 与 1 是合法值。
        assert!(pace_at(Some(0.0), 18_000, Some(RESET_MS), now).is_some());
        assert!(pace_at(Some(1.0), 18_000, Some(RESET_MS), now).is_some());
    }

    #[test]
    fn extreme_timestamps_do_not_overflow() {
        let pace = pace_at(Some(0.5), 18_000, Some(i64::MAX), i64::MIN).unwrap();
        assert_eq!(pace.expected_remaining, 1.0);
        let pace = pace_at(Some(0.5), 18_000, Some(i64::MIN), i64::MAX).unwrap();
        assert_eq!(pace.expected_remaining, 0.0);
    }
}
