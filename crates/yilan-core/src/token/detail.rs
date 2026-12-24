//! 二级页载荷：`kind ∈ cache | bucket | hourly | trend`。
//!
//! 四种形状与前端 `ui/src/lib/token/types.ts` 的联合类型逐字对齐。

use crate::token::aggregate::{distro, totals_in};
use crate::token::cost;
use crate::token::model::{
    TokenBucketDetail, TokenCacheDetail, TokenDetail, TokenDimension, TokenEvent, TokenHourRow,
    TokenHourlyDetail, TokenModelRow, TokenRange, TokenTrendDay, TokenTrendDetail,
};
use crate::token::windows::{self, Grid, Window, DAY_MS, HOUR_MS, TREND_DAYS};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DetailKind {
    Cache,
    Bucket,
    Hourly,
    Trend,
}

impl DetailKind {
    pub fn parse(value: Option<&str>) -> Self {
        match value
            .unwrap_or("cache")
            .trim()
            .to_ascii_lowercase()
            .as_str()
        {
            "bucket" => Self::Bucket,
            "hourly" => Self::Hourly,
            "trend" => Self::Trend,
            _ => Self::Cache,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cache => "cache",
            Self::Bucket => "bucket",
            Self::Hourly => "hourly",
            Self::Trend => "trend",
        }
    }
}

/// 构造二级页载荷；`bucket_start` 只对 `kind == bucket` 生效（0 / 缺失回落到当前桶）。
pub fn detail(
    kind: DetailKind,
    range: TokenRange,
    now_ms: i64,
    events: &[TokenEvent],
    bucket_start: Option<i64>,
) -> TokenDetail {
    match kind {
        DetailKind::Cache => TokenDetail::Cache(cache_detail(range, now_ms, events)),
        DetailKind::Bucket => {
            TokenDetail::Bucket(bucket_detail(range, now_ms, events, bucket_start))
        }
        DetailKind::Hourly => TokenDetail::Hourly(hourly_detail(range, now_ms, events)),
        DetailKind::Trend => TokenDetail::Trend(trend_detail(range, now_ms, events)),
    }
}

fn cache_detail(range: TokenRange, now_ms: i64, events: &[TokenEvent]) -> TokenCacheDetail {
    let window = windows::window(range, now_ms);
    let total = totals_in(events, window);
    let previous = totals_in(events, windows::previous_window(range, now_ms));
    // 今日 = 24 个小时桶；7 / 30 天 = 对应天桶。
    let grid = match range {
        TokenRange::Today => Grid::hour_grid(24, now_ms),
        _ => Grid::from_range(range, now_ms),
    };
    let series = hit_rate_series(&grid, events);
    let hit_rate = total.cache_hit_rate();
    let previous_hit_rate = previous.cache_hit_rate();
    let valid_buckets = series.iter().filter(|value| value.is_some()).count() as u64;
    let compare_label = if range == TokenRange::Today {
        "较昨日同期"
    } else {
        "较上一周期"
    };
    let saved_ratio = (total.usage.uncached_in > 0)
        .then_some(total.usage.cache_read as f64 / total.usage.uncached_in as f64);
    let compare_note = match (hit_rate, previous_hit_rate) {
        (Some(current), Some(previous)) => {
            format!("{:+.1} 个百分点", (current - previous) * 100.0)
        }
        _ => "无对照数据".to_string(),
    };
    TokenCacheDetail {
        kind: DetailKind::Cache.as_str().to_string(),
        range: range.as_str().to_string(),
        hit_rate,
        previous_hit_rate,
        usage: total.usage,
        series,
        labels: grid.labels.clone(),
        valid_buckets,
        total_buckets: grid.labels.len() as u64,
        compare_label: compare_label.to_string(),
        compare_note,
        saved_ratio,
    }
}

fn bucket_detail(
    range: TokenRange,
    now_ms: i64,
    events: &[TokenEvent],
    bucket_start: Option<i64>,
) -> TokenBucketDetail {
    let grid = Grid::from_range(range, now_ms);
    let index = bucket_start
        .filter(|start| *start > 0)
        .and_then(|start| grid.index_of(start))
        .or_else(|| grid.index_of(now_ms))
        .unwrap_or(0);
    let window = grid.bucket_window(index).unwrap_or(Window {
        start_ms: now_ms,
        end_ms: now_ms + 1,
    });
    let shift = range.days() * DAY_MS;
    let previous_window = Window {
        start_ms: window.start_ms - shift,
        end_ms: window.end_ms - shift,
    };
    let total = totals_in(events, window);
    let previous = totals_in(events, previous_window);
    let (models, _) = distro(events, window, TokenDimension::Model, cost::table());
    let label = grid.labels.get(index).cloned().unwrap_or_default();
    let previous_label = if grid.unit_ms == HOUR_MS {
        format!("昨日 {label}:00")
    } else {
        format!("前一日 {}", windows::day_label(window.start_ms - DAY_MS))
    };
    TokenBucketDetail {
        kind: DetailKind::Bucket.as_str().to_string(),
        range: range.as_str().to_string(),
        bucket_label: if grid.unit_ms == HOUR_MS {
            format!("今日 {label}:00")
        } else {
            label
        },
        start_ms: window.start_ms,
        usage: (total.requests > 0).then_some(total.usage),
        requests: total.requests,
        previous: (previous.requests > 0).then_some(previous.usage),
        previous_label,
        top_models: models
            .into_iter()
            .map(|row| TokenModelRow {
                label: row.label,
                usage: row.usage,
                share: row.share,
            })
            .collect(),
    }
}

fn hourly_detail(range: TokenRange, now_ms: i64, events: &[TokenEvent]) -> TokenHourlyDetail {
    let grid = Grid::from_range(TokenRange::Today, now_ms);
    let mut hours = Vec::with_capacity(grid.starts.len());
    for (index, label) in grid.labels.iter().enumerate() {
        let Some(window) = grid.bucket_window(index) else {
            continue;
        };
        let totals = totals_in(events, window);
        let has_data = totals.requests > 0;
        hours.push(TokenHourRow {
            label: label.clone(),
            cache_read: has_data.then_some(totals.usage.cache_read),
            uncached_in: has_data.then_some(totals.usage.uncached_in),
            output: has_data.then_some(totals.usage.output),
        });
    }
    TokenHourlyDetail {
        kind: DetailKind::Hourly.as_str().to_string(),
        range: range.as_str().to_string(),
        hours,
    }
}

fn trend_detail(range: TokenRange, now_ms: i64, events: &[TokenEvent]) -> TokenTrendDetail {
    let grid = Grid::day_grid(TREND_DAYS, now_ms);
    let series = hit_rate_series(&grid, events);
    let mut days = Vec::with_capacity(grid.starts.len());
    for (index, label) in grid.labels.iter().enumerate() {
        let Some(window) = grid.bucket_window(index) else {
            continue;
        };
        let totals = totals_in(events, window);
        days.push(TokenTrendDay {
            label: label.clone(),
            date: windows::day_date_label(window.start_ms),
            usage: (totals.requests > 0).then_some(totals.usage),
            requests: totals.requests,
            hit_rate: series.get(index).copied().flatten(),
        });
    }
    TokenTrendDetail {
        kind: DetailKind::Trend.as_str().to_string(),
        range: range.as_str().to_string(),
        days,
    }
}

fn hit_rate_series(grid: &Grid, events: &[TokenEvent]) -> Vec<Option<f64>> {
    let mut cache_read = vec![0u64; grid.starts.len()];
    let mut uncached = vec![0u64; grid.starts.len()];
    for event in events {
        if let Some(index) = grid.index_of(event.ts_ms) {
            cache_read[index] = cache_read[index].saturating_add(event.usage.cache_read);
            uncached[index] = uncached[index].saturating_add(event.usage.uncached_in);
        }
    }
    cache_read
        .iter()
        .zip(uncached.iter())
        .map(|(read, uncached)| {
            let denominator = read.saturating_add(*uncached);
            (denominator > 0).then_some(*read as f64 / denominator as f64)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::token::model::TokenUsage;
    use crate::token::windows::day_start_ms;

    const NOW: i64 = 1_797_163_738_000;

    fn event(session: &str, cwd: &str, model: &str, ts_ms: i64, usage: TokenUsage) -> TokenEvent {
        TokenEvent {
            session_id: session.to_string(),
            cwd: cwd.to_string(),
            provider: "deepseek-account".to_string(),
            model: model.to_string(),
            ts_ms,
            usage,
        }
    }

    fn usage(uncached_in: u64, output: u64, cache_read: u64) -> TokenUsage {
        TokenUsage {
            uncached_in,
            output,
            cache_read,
            cache_write: 0,
        }
    }

    #[test]
    fn cache_today_series_is_24_hour_buckets_with_exact_rate() {
        let events = vec![event("s", "/w/a", "m", NOW - 1_000, usage(250, 10, 750))];
        match detail(DetailKind::Cache, TokenRange::Today, NOW, &events, None) {
            TokenDetail::Cache(detail) => {
                assert_eq!(detail.kind, "cache");
                assert_eq!(detail.range, "today");
                assert_eq!(detail.total_buckets, 24);
                assert_eq!(detail.series.len(), 24);
                assert_eq!(detail.labels.len(), 24);
                assert_eq!(detail.labels[0], "00:00");
                assert_eq!(detail.labels[20], "20:00");
                assert_eq!(detail.valid_buckets, 1);
                assert_eq!(detail.series[20], Some(0.75));
                assert_eq!(detail.series[19], None, "空桶不补 0");
                assert!((detail.hit_rate.unwrap() - 0.75).abs() < 1e-12);
                assert_eq!(
                    detail.saved_ratio,
                    Some(3.0),
                    "节省倍数 = 缓存读 ÷ 未缓存输入"
                );
                assert_eq!(detail.usage.cache_read, 750);
                assert_eq!(detail.compare_label, "较昨日同期");
                assert_eq!(detail.compare_note, "无对照数据");
            }
            other => panic!("应为 cache，实际 {other:?}"),
        }
    }

    #[test]
    fn cache_week_series_is_seven_day_buckets() {
        let events = vec![event("s", "/w/a", "m", NOW - 1_000, usage(250, 0, 750))];
        match detail(DetailKind::Cache, TokenRange::Days7, NOW, &events, None) {
            TokenDetail::Cache(detail) => {
                assert_eq!(detail.range, "days7");
                assert_eq!(detail.total_buckets, 7);
                assert_eq!(detail.series.len(), 7);
                assert_eq!(detail.labels.len(), 7);
                assert_eq!(detail.labels[6], "12/13");
                assert_eq!(detail.valid_buckets, 1);
                assert_eq!(detail.series[6], Some(0.75));
                assert!(detail.series[..6].iter().all(Option::is_none));
            }
            other => panic!("应为 cache，实际 {other:?}"),
        }
    }

    #[test]
    fn cache_compare_note_reports_percentage_points() {
        let today = day_start_ms(NOW);
        let events = vec![
            event("s", "/w/a", "m", today + HOUR_MS, usage(250, 0, 750)),
            event(
                "s",
                "/w/a",
                "m",
                today - DAY_MS + HOUR_MS,
                usage(500, 0, 500),
            ),
        ];
        match detail(DetailKind::Cache, TokenRange::Today, NOW, &events, None) {
            TokenDetail::Cache(detail) => {
                assert_eq!(detail.compare_note, "+25.0 个百分点");
            }
            other => panic!("应为 cache，实际 {other:?}"),
        }
    }

    #[test]
    fn bucket_detail_selects_requested_hour_and_same_hour_yesterday() {
        let today = day_start_ms(NOW);
        let events = vec![
            event("s", "/w/a", "m", today + 9 * HOUR_MS + 1, usage(10, 0, 0)),
            event(
                "s",
                "/w/a",
                "m",
                today - DAY_MS + 9 * HOUR_MS + 1,
                usage(4, 0, 0),
            ),
            event("s", "/w/a", "m", today + 10 * HOUR_MS, usage(99, 0, 0)),
        ];
        match detail(
            DetailKind::Bucket,
            TokenRange::Today,
            NOW,
            &events,
            Some(today + 9 * HOUR_MS),
        ) {
            TokenDetail::Bucket(detail) => {
                assert_eq!(detail.kind, "bucket");
                assert_eq!(detail.bucket_label, "今日 09:00");
                assert_eq!(detail.start_ms, today + 9 * HOUR_MS);
                assert_eq!(detail.usage.unwrap().uncached_in, 10);
                assert_eq!(detail.requests, 1);
                assert_eq!(detail.previous.unwrap().uncached_in, 4);
                assert_eq!(detail.previous_label, "昨日 09:00");
                assert_eq!(detail.top_models.len(), 1);
                assert_eq!(detail.top_models[0].label, "m");
            }
            other => panic!("应为 bucket，实际 {other:?}"),
        }
    }

    #[test]
    fn bucket_detail_defaults_to_current_bucket_and_none_usage() {
        match detail(DetailKind::Bucket, TokenRange::Today, NOW, &[], Some(0)) {
            TokenDetail::Bucket(detail) => {
                assert_eq!(detail.bucket_label, "今日 20:00");
                assert_eq!(detail.usage, None);
                assert_eq!(detail.requests, 0);
                assert!(detail.top_models.is_empty());
            }
            other => panic!("应为 bucket，实际 {other:?}"),
        }
    }

    #[test]
    fn hourly_detail_buckets_24_hours_with_none_for_empty_hours() {
        let today = day_start_ms(NOW);
        let events = vec![event("s", "/w/a", "m", today + 2 * HOUR_MS, usage(3, 4, 5))];
        match detail(DetailKind::Hourly, TokenRange::Today, NOW, &events, None) {
            TokenDetail::Hourly(detail) => {
                assert_eq!(detail.kind, "hourly");
                assert_eq!(detail.hours.len(), 24);
                assert_eq!(detail.hours[2].label, "02");
                assert_eq!(detail.hours[2].cache_read, Some(5));
                assert_eq!(detail.hours[2].uncached_in, Some(3));
                assert_eq!(detail.hours[2].output, Some(4));
                assert_eq!(detail.hours[3].cache_read, None);
            }
            other => panic!("应为 hourly，实际 {other:?}"),
        }
    }

    #[test]
    fn trend_detail_is_capped_at_33_days_independent_of_range() {
        match detail(DetailKind::Trend, TokenRange::Today, NOW, &[], None) {
            TokenDetail::Trend(detail) => {
                assert_eq!(detail.kind, "trend");
                assert_eq!(detail.days.len(), 33);
                assert_eq!(detail.days[0].date, "2026-11-11");
                assert_eq!(detail.days[32].label, "12/13");
                assert!(detail.days.iter().all(|day| day.usage.is_none()));
                assert!(detail.days.iter().all(|day| day.hit_rate.is_none()));
            }
            other => panic!("应为 trend，实际 {other:?}"),
        }
    }

    #[test]
    fn trend_detail_reports_daily_usage_and_rate() {
        let events = vec![event("s", "/w/a", "m", NOW - 1_000, usage(25, 1, 75))];
        match detail(DetailKind::Trend, TokenRange::Days7, NOW, &events, None) {
            TokenDetail::Trend(detail) => {
                let today = detail.days.last().unwrap();
                assert_eq!(today.usage.unwrap().cache_read, 75);
                assert_eq!(today.requests, 1);
                assert!((today.hit_rate.unwrap() - 0.75).abs() < 1e-12);
            }
            other => panic!("应为 trend，实际 {other:?}"),
        }
    }

    #[test]
    fn empty_cache_detail_keeps_none_rate_and_zero_valid_buckets() {
        match detail(DetailKind::Cache, TokenRange::Days30, NOW, &[], None) {
            TokenDetail::Cache(detail) => {
                assert_eq!(detail.range, "days30");
                assert_eq!(detail.hit_rate, None);
                assert_eq!(detail.saved_ratio, None);
                assert_eq!(detail.total_buckets, 30);
                assert_eq!(detail.labels.len(), 30);
                assert_eq!(detail.valid_buckets, 0);
                assert!(detail.series.iter().all(Option::is_none));
            }
            other => panic!("应为 cache，实际 {other:?}"),
        }
    }
}
