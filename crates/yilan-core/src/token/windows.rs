//! 时间窗口与分桶：时区固定 Asia/Shanghai（UTC+8，无夏令时）。
//!
//! 全部使用 epoch ms；日边界 = 本地 00:00，周一起算由日边界派生。

pub const TZ_OFFSET_MS: i64 = 8 * 3_600_000;
pub const HOUR_MS: i64 = 3_600_000;
pub const DAY_MS: i64 = 86_400_000;
/// 折线 / 柱图回溯天数（四族 sparkline）。
pub const SPARKLINE_DAYS: i64 = 14;
/// 天趋势二级页展示上限。
pub const TREND_DAYS: i64 = 33;
/// 快照 / 二级页需要的最早事件：30 天窗口 + 30 天同期 + 33 天趋势取最大值。
pub const LOAD_DAYS: i64 = 60;

/// 半开区间 `[start_ms, end_ms)`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    pub start_ms: i64,
    pub end_ms: i64,
}

impl Window {
    pub fn contains(&self, ts_ms: i64) -> bool {
        ts_ms >= self.start_ms && ts_ms < self.end_ms
    }

    pub fn span_ms(&self) -> i64 {
        self.end_ms.saturating_sub(self.start_ms)
    }
}

/// 本地日 00:00 的 epoch ms。
pub fn day_start_ms(ts_ms: i64) -> i64 {
    let local = ts_ms.saturating_add(TZ_OFFSET_MS);
    local - local.rem_euclid(DAY_MS) - TZ_OFFSET_MS
}

/// 本地整点 00 分的 epoch ms。
pub fn hour_start_ms(ts_ms: i64) -> i64 {
    let local = ts_ms.saturating_add(TZ_OFFSET_MS);
    local - local.rem_euclid(HOUR_MS) - TZ_OFFSET_MS
}

/// 本地「HH」。
pub fn hour_label(ts_ms: i64) -> String {
    let local = ts_ms.saturating_add(TZ_OFFSET_MS);
    let hour = local.rem_euclid(DAY_MS) / HOUR_MS;
    format!("{hour:02}")
}

/// 本地「M/D」。
pub fn day_label(ts_ms: i64) -> String {
    let (_, month, day) = civil_from_days(day_index(ts_ms));
    format!("{month}/{day}")
}

/// 本地「YYYY-MM-DD」。
pub fn day_date_label(ts_ms: i64) -> String {
    let (year, month, day) = civil_from_days(day_index(ts_ms));
    format!("{year:04}-{month:02}-{day:02}")
}

fn day_index(ts_ms: i64) -> i64 {
    ts_ms.saturating_add(TZ_OFFSET_MS).div_euclid(DAY_MS)
}

/// 由本地日序号取 (年, 月, 日)。Howard Hinnant 的 civil_from_days。
pub fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = doy - (153 * mp + 2) / 5 + 1; // [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 }; // [1, 12]
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// 当前范围窗口：今日 `[今天 00:00, now)`；7 / 30 天含今日。
pub fn window(range: crate::token::TokenRange, now_ms: i64) -> Window {
    let today = day_start_ms(now_ms);
    let start = match range {
        crate::token::TokenRange::Today => today,
        _ => today - (range.days() - 1) * DAY_MS,
    };
    Window {
        start_ms: start,
        end_ms: now_ms.saturating_add(1),
    }
}

/// 上一周期同期：整体左移一个跨度（今日 = 昨日同一时刻，7 / 30 天 = 前一个等长周期）。
pub fn previous_window(range: crate::token::TokenRange, now_ms: i64) -> Window {
    let current = window(range, now_ms);
    let shift = range.days() * DAY_MS;
    Window {
        start_ms: current.start_ms - shift,
        end_ms: current.end_ms - shift,
    }
}

/// 快照 / 二级页需要的最早事件时间。
pub fn load_start_ms(now_ms: i64) -> i64 {
    day_start_ms(now_ms) - LOAD_DAYS * DAY_MS
}

/// 「Token 快照」在给定范围下需要的最早事件时间：
/// 当前窗口 + 上一周期 + 14 天 sparkline，取最早。
pub fn snapshot_load_start_ms(range: crate::token::TokenRange, now_ms: i64) -> i64 {
    let current = window(range, now_ms).start_ms;
    let previous = previous_window(range, now_ms).start_ms;
    let sparkline = day_start_ms(now_ms) - (SPARKLINE_DAYS - 1) * DAY_MS;
    current.min(previous).min(sparkline)
}

/// 「Token 二级详情」在给定 kind / 范围下需要的最早事件时间。
/// 趋势页固定 33 天（与 range 无关）；其余只需当前 + 上一周期。
pub fn detail_load_start_ms(trend: bool, range: crate::token::TokenRange, now_ms: i64) -> i64 {
    let current = window(range, now_ms).start_ms;
    let previous = previous_window(range, now_ms).start_ms;
    let base = current.min(previous);
    if trend {
        base.min(day_start_ms(now_ms) - (TREND_DAYS - 1) * DAY_MS)
    } else {
        base
    }
}

/// 分桶网格：今日 24 个小时桶；7 / 30 天天桶。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grid {
    pub starts: Vec<i64>,
    pub unit_ms: i64,
    pub labels: Vec<String>,
}

impl Grid {
    pub fn from_range(range: crate::token::TokenRange, now_ms: i64) -> Self {
        let today = day_start_ms(now_ms);
        match range {
            crate::token::TokenRange::Today => {
                let starts: Vec<i64> = (0..24).map(|hour| today + hour * HOUR_MS).collect();
                let labels = starts.iter().map(|start| hour_label(*start)).collect();
                Self {
                    starts,
                    unit_ms: HOUR_MS,
                    labels,
                }
            }
            _ => {
                let count = range.days();
                let first = today - (count - 1) * DAY_MS;
                let starts: Vec<i64> = (0..count).map(|index| first + index * DAY_MS).collect();
                let labels = starts.iter().map(|start| day_label(*start)).collect();
                Self {
                    starts,
                    unit_ms: DAY_MS,
                    labels,
                }
            }
        }
    }

    /// 以本地今日 00:00 起的 N 个小时桶，label 形如 `00:00`（缓存命中页用）。
    pub fn hour_grid(hours: i64, now_ms: i64) -> Self {
        let count = hours.max(1);
        let first = day_start_ms(now_ms);
        let starts: Vec<i64> = (0..count).map(|index| first + index * HOUR_MS).collect();
        let labels = starts
            .iter()
            .map(|start| format!("{}:00", hour_label(*start)))
            .collect();
        Self {
            starts,
            unit_ms: HOUR_MS,
            labels,
        }
    }

    /// 以今日结尾的 N 天天桶网格（天趋势 / 14 点走势用）。
    pub fn day_grid(days: i64, now_ms: i64) -> Self {
        let count = days.max(1);
        let today = day_start_ms(now_ms);
        let first = today - (count - 1) * DAY_MS;
        let starts: Vec<i64> = (0..count).map(|index| first + index * DAY_MS).collect();
        let labels = starts.iter().map(|start| day_label(*start)).collect();
        Self {
            starts,
            unit_ms: DAY_MS,
            labels,
        }
    }

    /// 上移一个跨度的同构网格。
    pub fn shifted(&self, shift_ms: i64) -> Self {
        let starts: Vec<i64> = self.starts.iter().map(|start| start - shift_ms).collect();
        let same_kind = self.unit_ms == DAY_MS;
        let labels = starts
            .iter()
            .map(|start| {
                if same_kind {
                    day_label(*start)
                } else {
                    hour_label(*start)
                }
            })
            .collect();
        Self {
            starts,
            unit_ms: self.unit_ms,
            labels,
        }
    }

    pub fn index_of(&self, ts_ms: i64) -> Option<usize> {
        let first = *self.starts.first()?;
        if ts_ms < first {
            return None;
        }
        let index = ((ts_ms - first) / self.unit_ms) as usize;
        (index < self.starts.len()).then_some(index)
    }

    pub fn bucket_window(&self, index: usize) -> Option<Window> {
        let start = *self.starts.get(index)?;
        Some(Window {
            start_ms: start,
            end_ms: start + self.unit_ms,
        })
    }

    /// 按网格分桶，返回每桶是否出现过事件。
    pub fn bucket_index_for_label(&self, label: &str) -> Option<usize> {
        self.labels.iter().position(|item| item == label)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::token::TokenRange;

    /// 2026-12-13 20:08:58 +08:00
    const NOW: i64 = 1_797_163_738_000;

    #[test]
    fn day_and_hour_bounds_are_shanghai_midnight() {
        let start = day_start_ms(NOW);
        let (year, month, day) = civil_from_days(day_index(NOW));
        assert_eq!((year, month, day), (2026, 12, 13));
        assert_eq!(start % DAY_MS, 16 * HOUR_MS);
        assert!(start <= NOW && NOW < start + DAY_MS);
        assert_eq!(hour_start_ms(NOW) % HOUR_MS, 0);
        assert_eq!(hour_label(hour_start_ms(NOW)), "20");
        assert_eq!(day_label(NOW), "12/13");
    }

    #[test]
    fn today_window_covers_midnight_to_now() {
        let today = window(TokenRange::Today, NOW);
        assert_eq!(today.start_ms, day_start_ms(NOW));
        assert_eq!(today.end_ms, NOW + 1);
        assert!(today.contains(day_start_ms(NOW)));
        assert!(!today.contains(day_start_ms(NOW) - 1));
        assert!(!today.contains(NOW + 1));
    }

    #[test]
    fn seven_and_thirty_day_windows_include_today() {
        let seven = window(TokenRange::Days7, NOW);
        assert_eq!(seven.start_ms, day_start_ms(NOW) - 6 * DAY_MS);
        let thirty = window(TokenRange::Days30, NOW);
        assert_eq!(thirty.start_ms, day_start_ms(NOW) - 29 * DAY_MS);
    }

    #[test]
    fn previous_window_is_same_length_and_ends_yesterday_same_time() {
        let today = previous_window(TokenRange::Today, NOW);
        assert_eq!(today.start_ms, day_start_ms(NOW) - DAY_MS);
        assert_eq!(today.end_ms, NOW + 1 - DAY_MS);

        let seven = previous_window(TokenRange::Days7, NOW);
        assert_eq!(seven.span_ms(), window(TokenRange::Days7, NOW).span_ms());
        assert_eq!(seven.end_ms, NOW + 1 - 7 * DAY_MS);
        assert_eq!(seven.start_ms, day_start_ms(NOW) - 13 * DAY_MS);
    }

    #[test]
    fn today_grid_has_24_hour_buckets_and_day_grids_match_range() {
        let grid = Grid::from_range(TokenRange::Today, NOW);
        assert_eq!(grid.starts.len(), 24);
        assert_eq!(grid.labels.first().unwrap(), "00");
        assert_eq!(grid.labels.last().unwrap(), "23");
        assert_eq!(grid.index_of(day_start_ms(NOW) + 20 * HOUR_MS), Some(20));
        assert_eq!(grid.index_of(day_start_ms(NOW) - 1), None);

        let week = Grid::from_range(TokenRange::Days7, NOW);
        assert_eq!(week.starts.len(), 7);
        assert_eq!(week.labels.last().unwrap(), &day_label(NOW));
        let month = Grid::from_range(TokenRange::Days30, NOW);
        assert_eq!(month.starts.len(), 30);
    }

    #[test]
    fn hour_grid_covers_today_with_hourly_minute_labels() {
        let grid = Grid::hour_grid(24, NOW);
        assert_eq!(grid.starts.len(), 24);
        assert_eq!(grid.unit_ms, HOUR_MS);
        assert_eq!(grid.labels[0], "00:00");
        assert_eq!(grid.labels[20], "20:00");
        assert_eq!(grid.labels[23], "23:00");
        assert_eq!(grid.index_of(day_start_ms(NOW)), Some(0));
        assert_eq!(
            grid.index_of(day_start_ms(NOW) + 20 * HOUR_MS + 59 * 60_000),
            Some(20)
        );
        // 跨天边界：昨日 23:59 不在网格内，今日 23:59 落最后一桶，次日 00:00 出界。
        assert_eq!(grid.index_of(day_start_ms(NOW) - 1), None);
        assert_eq!(
            grid.index_of(day_start_ms(NOW) + 23 * HOUR_MS + 59 * 60_000),
            Some(23)
        );
        assert_eq!(grid.index_of(day_start_ms(NOW) + DAY_MS), None);
    }

    #[test]
    fn shifted_grid_maps_previous_period() {
        let grid = Grid::from_range(TokenRange::Today, NOW);
        let prev = grid.shifted(DAY_MS);
        assert_eq!(prev.starts[20], grid.starts[20] - DAY_MS);
        assert_eq!(prev.unit_ms, HOUR_MS);
        assert_eq!(prev.labels[20], "20");
    }

    #[test]
    fn load_start_covers_thirty_day_window_plus_previous() {
        let start = load_start_ms(NOW);
        assert!(start <= previous_window(TokenRange::Days30, NOW).start_ms);
    }

    #[test]
    fn snapshot_load_start_is_scoped_by_range_not_always_sixty_days() {
        let today = snapshot_load_start_ms(TokenRange::Today, NOW);
        let week = snapshot_load_start_ms(TokenRange::Days7, NOW);
        let month = snapshot_load_start_ms(TokenRange::Days30, NOW);
        // 今日 / 7 天都只需要 14 天 sparkline；30 天要 30+30 天。
        assert_eq!(today, day_start_ms(NOW) - (SPARKLINE_DAYS - 1) * DAY_MS);
        assert_eq!(week, today);
        assert!(month <= previous_window(TokenRange::Days30, NOW).start_ms);
        assert!(month < week);
        assert!(today > load_start_ms(NOW), "今日不该再加载 60 天");
    }

    #[test]
    fn detail_load_start_only_uses_trend_window_for_trend() {
        let today_cache = detail_load_start_ms(false, TokenRange::Today, NOW);
        assert_eq!(
            today_cache,
            previous_window(TokenRange::Today, NOW).start_ms
        );
        let today_trend = detail_load_start_ms(true, TokenRange::Today, NOW);
        assert_eq!(today_trend, day_start_ms(NOW) - (TREND_DAYS - 1) * DAY_MS);
        let week_cache = detail_load_start_ms(false, TokenRange::Days7, NOW);
        assert_eq!(week_cache, previous_window(TokenRange::Days7, NOW).start_ms);
        let month_cache = detail_load_start_ms(false, TokenRange::Days30, NOW);
        assert_eq!(
            month_cache,
            previous_window(TokenRange::Days30, NOW).start_ms
        );
        assert!(today_cache > today_trend);
    }

    #[test]
    fn civil_dates_round_trip_across_leap_years() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        // 2024-02-29
        assert_eq!(civil_from_days(19_782), (2024, 2, 29));
    }
}
