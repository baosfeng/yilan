//! 聚合口径：窗口合计、分桶序列、维度分布、sparkline 与快照。
//!
//! 全部为纯函数：输入事件切片与 now，输出可直接序列化的快照。

use std::collections::{BTreeMap, HashSet};

use crate::token::blocks;
use crate::token::cost::{self, PriceTable, TokenCostTotals};
use crate::token::model::{
    TokenBucket, TokenDimension, TokenDistroRow, TokenDistroSummary, TokenEvent, TokenRange,
    TokenSnapshot, TokenSparklines, TokenTotals, TokenUsage,
};
use crate::token::windows::{self, Grid, Window};

/// 窗口内合计（含请求数）。
pub fn totals_in(events: &[TokenEvent], window: Window) -> TokenTotals {
    let mut totals = TokenTotals::default();
    for event in events {
        if window.contains(event.ts_ms) {
            totals.add_event(event);
        }
    }
    totals
}

/// 窗口内去重会话数。
pub fn sessions_in(events: &[TokenEvent], window: Window) -> u64 {
    let mut sessions: HashSet<&str> = HashSet::new();
    for event in events {
        if window.contains(event.ts_ms) {
            sessions.insert(event.session_id.as_str());
        }
    }
    sessions.len() as u64
}

/// 按网格分桶；`previous` 网格同时填充每桶的同期值。
pub fn buckets_for(
    grid: &Grid,
    previous: Option<&Grid>,
    events: &[TokenEvent],
) -> Vec<TokenBucket> {
    let count = grid.starts.len();
    let mut usage: Vec<Option<TokenUsage>> = vec![None; count];
    let mut requests = vec![0u64; count];
    let mut previous_usage: Vec<Option<TokenUsage>> = vec![None; count];

    for event in events {
        if let Some(index) = grid.index_of(event.ts_ms) {
            usage[index]
                .get_or_insert_with(TokenUsage::default)
                .add(&event.usage);
            requests[index] = requests[index].saturating_add(1);
        }
        if let Some(previous_grid) = previous {
            if let Some(index) = previous_grid.index_of(event.ts_ms) {
                if let Some(slot) = previous_usage.get_mut(index) {
                    slot.get_or_insert_with(TokenUsage::default)
                        .add(&event.usage);
                }
            }
        }
    }

    (0..count)
        .map(|index| TokenBucket {
            label: grid.labels[index].clone(),
            start_ms: grid.starts[index],
            usage: usage[index],
            requests: requests[index],
            previous: previous_usage[index],
        })
        .collect()
}

/// 当前范围的主序列（含每桶同期值）。
pub fn series(range: TokenRange, now_ms: i64, events: &[TokenEvent]) -> Vec<TokenBucket> {
    let grid = Grid::from_range(range, now_ms);
    let shift = range.days() * windows::DAY_MS;
    let previous = grid.shifted(shift);
    buckets_for(&grid, Some(&previous), events)
}

/// 上一周期同期序列（只填 usage）。
pub fn previous_series(range: TokenRange, now_ms: i64, events: &[TokenEvent]) -> Vec<TokenBucket> {
    let grid = Grid::from_range(range, now_ms);
    let shift = range.days() * windows::DAY_MS;
    buckets_for(&grid.shifted(shift), None, events)
}

/// 四族 14 点 sparkline：未缓存输入 / 输出 / 缓存读 / 请求数。
pub fn sparklines(now_ms: i64, events: &[TokenEvent]) -> TokenSparklines {
    let grid = Grid::day_grid(windows::SPARKLINE_DAYS, now_ms);
    let count = grid.starts.len();
    let mut uncached_in = vec![0u64; count];
    let mut output = vec![0u64; count];
    let mut cache_read = vec![0u64; count];
    let mut requests = vec![0u64; count];
    for event in events {
        if let Some(index) = grid.index_of(event.ts_ms) {
            uncached_in[index] = uncached_in[index].saturating_add(event.usage.uncached_in);
            output[index] = output[index].saturating_add(event.usage.output);
            cache_read[index] = cache_read[index].saturating_add(event.usage.cache_read);
            requests[index] = requests[index].saturating_add(1);
        }
    }
    TokenSparklines {
        uncached_in,
        output,
        cache_read,
        requests,
    }
}

struct Group {
    label: String,
    usage: TokenUsage,
    requests: u64,
    sessions: HashSet<String>,
    cost: TokenCostTotals,
}

/// 维度分布：Top 8 + 窗口全量汇总。
///
/// `share` 的分母是该窗口内该维度的**全部**合计，不是 TopN 求和。
pub fn distro(
    events: &[TokenEvent],
    window: Window,
    dimension: TokenDimension,
    table: &PriceTable,
) -> (Vec<TokenDistroRow>, TokenDistroSummary) {
    let mut groups: BTreeMap<String, Group> = BTreeMap::new();
    let mut summary = TokenDistroSummary::default();
    let mut sessions: HashSet<&str> = HashSet::new();

    for event in events {
        if !window.contains(event.ts_ms) {
            continue;
        }
        let (key, label) = dimension_key(event, dimension);
        let group = groups.entry(key).or_insert_with(|| Group {
            label,
            usage: TokenUsage::default(),
            requests: 0,
            sessions: HashSet::new(),
            cost: TokenCostTotals::default(),
        });
        group.usage.add(&event.usage);
        group.requests = group.requests.saturating_add(1);
        group.sessions.insert(event.session_id.clone());
        match table.cost(&event.model, &event.usage) {
            Some(amounts) => group.cost.add_amounts(amounts),
            None => group.cost.miss(),
        }
        summary.usage.add(&event.usage);
        summary.requests = summary.requests.saturating_add(1);
        sessions.insert(event.session_id.as_str());
    }
    summary.sessions = sessions.len() as u64;

    let grand_total = summary.usage.total();
    let mut rows: Vec<TokenDistroRow> = groups
        .into_iter()
        .map(|(key, group)| {
            let total = group.usage.total();
            TokenDistroRow {
                key,
                label: group.label,
                color_index: 0,
                usage: group.usage,
                requests: group.requests,
                sessions: group.sessions.len() as u64,
                share: share_of(total, grand_total),
                cost: (group.cost.priced_events > 0).then_some(group.cost.total),
            }
        })
        .collect();
    rows.sort_by(|left, right| {
        right
            .usage
            .total()
            .cmp(&left.usage.total())
            .then_with(|| left.key.cmp(&right.key))
    });
    rows.truncate(8);
    for (index, row) in rows.iter_mut().enumerate() {
        row.color_index = index as u8;
    }
    (rows, summary)
}

fn share_of(value: u64, denominator: u64) -> f64 {
    if denominator == 0 {
        0.0
    } else {
        value as f64 / denominator as f64
    }
}

fn dimension_key(event: &TokenEvent, dimension: TokenDimension) -> (String, String) {
    match dimension {
        TokenDimension::Project => (
            event.cwd.clone(),
            if event.cwd.is_empty() {
                "—".to_string()
            } else {
                event
                    .cwd
                    .rsplit('/')
                    .find(|part| !part.is_empty())
                    .unwrap_or("/")
                    .to_string()
            },
        ),
        TokenDimension::Model => (
            format!("{}:{}", event.provider, event.model),
            event.model.clone(),
        ),
        // 会话维度：键 = 完整 session_id，标签 = 「项目名 · 8 位会话 id」。
        TokenDimension::Session => (event.session_id.clone(), session_label(event)),
    }
}

/// 会话行的展示名：项目名 + 会话 id 前 8 位；缺 cwd 时只留 id。
fn session_label(event: &TokenEvent) -> String {
    let short: String = event.session_id.chars().take(8).collect();
    let project = event
        .cwd
        .rsplit('/')
        .find(|part| !part.is_empty())
        .unwrap_or_default();
    if project.is_empty() {
        if short.is_empty() {
            "—".to_string()
        } else {
            short
        }
    } else {
        format!("{project} · {short}")
    }
}

/// 汇总快照：今日 / 7 天 / 30 天共用一套口径。
pub fn snapshot(
    range: TokenRange,
    dimension: TokenDimension,
    now_ms: i64,
    events: &[TokenEvent],
) -> TokenSnapshot {
    snapshot_with(range, dimension, now_ms, events, cost::table())
}

/// 指定定价表的快照（单测与 CLI 用；GUI 走 `snapshot` 的进程内表）。
pub fn snapshot_with(
    range: TokenRange,
    dimension: TokenDimension,
    now_ms: i64,
    events: &[TokenEvent],
    table: &PriceTable,
) -> TokenSnapshot {
    let current = windows::window(range, now_ms);
    let previous_window = windows::previous_window(range, now_ms);
    let totals = totals_in(events, current);
    let previous = totals_in(events, previous_window);
    let (distro, summary) = distro(events, current, dimension, table);
    let cost_current = cost::totals_in(table, events, current);
    let cost_previous = cost::totals_in(table, events, previous_window);
    TokenSnapshot {
        range: range.as_str().to_string(),
        dimension: dimension.as_str().to_string(),
        generated_ms: now_ms,
        totals,
        previous,
        cache_hit_rate: totals.cache_hit_rate(),
        cache_hit_rate_previous: previous.cache_hit_rate(),
        series: series(range, now_ms, events),
        previous_series: previous_series(range, now_ms, events),
        distro,
        summary,
        sparklines: sparklines(now_ms, events),
        cost: (!cost_current.is_idle()).then_some(cost_current),
        cost_previous: (!cost_previous.is_idle()).then_some(cost_previous),
        cost_currency: table.currency().to_string(),
        unpriced_models: cost::unpriced_models(table, events, current),
        blocks: blocks::report(table, now_ms, events),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::token::windows::{day_start_ms, DAY_MS, HOUR_MS};

    /// 2026-12-13 20:08:58 +08:00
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
    fn totals_filter_by_window_and_count_requests() {
        let events = vec![
            event("s1", "/a", "m", NOW - 1_000, usage(10, 5, 100)),
            event("s2", "/a", "m", NOW - 2_000, usage(1, 1, 1)),
        ];
        let totals = totals_in(&events, windows::window(TokenRange::Today, NOW));
        assert_eq!(totals.requests, 2);
        assert_eq!(totals.usage.uncached_in, 11);
        assert_eq!(totals.usage.total(), 118);
        let empty = totals_in(
            &events,
            windows::Window {
                start_ms: 0,
                end_ms: 1,
            },
        );
        assert_eq!(empty.requests, 0);
    }

    #[test]
    fn cache_hit_rate_uses_read_and_uncached_only() {
        let mut totals = TokenTotals::default();
        totals.add_event(&event("s", "/a", "m", NOW, usage(250, 999, 750)));
        let rate = totals.cache_hit_rate().expect("分母非 0 应有值");
        assert!((rate - 0.75).abs() < 1e-12);
        // 输出不参与分母
        let only_output = TokenTotals {
            usage: usage(0, 10, 0),
            requests: 1,
        };
        assert_eq!(only_output.cache_hit_rate(), None);
    }

    #[test]
    fn today_series_has_24_hours_and_none_for_empty_buckets() {
        let today = day_start_ms(NOW);
        let events = vec![event(
            "s",
            "/a",
            "m",
            today + 3 * HOUR_MS + 5,
            usage(1, 2, 3),
        )];
        let buckets = series(TokenRange::Today, NOW, &events);
        assert_eq!(buckets.len(), 24);
        assert_eq!(buckets[3].usage, Some(usage(1, 2, 3)));
        assert_eq!(buckets[3].requests, 1);
        assert_eq!(buckets[2].usage, None);
        assert_eq!(buckets[3].previous, None);
        assert_eq!(buckets[0].start_ms, today);
    }

    #[test]
    fn series_previous_points_at_yesterday_same_hour() {
        let today = day_start_ms(NOW);
        let events = vec![event(
            "s",
            "/a",
            "m",
            today - DAY_MS + 3 * HOUR_MS,
            usage(7, 0, 0),
        )];
        let buckets = series(TokenRange::Today, NOW, &events);
        assert_eq!(buckets[3].usage, None);
        assert_eq!(buckets[3].previous, Some(usage(7, 0, 0)));
        let previous = previous_series(TokenRange::Today, NOW, &events);
        assert_eq!(previous.len(), 24);
        assert_eq!(previous[3].usage, Some(usage(7, 0, 0)));
        assert_eq!(previous[3].previous, None);
    }

    #[test]
    fn seven_and_thirty_day_series_are_day_buckets() {
        let events = vec![event(
            "s",
            "/a",
            "m",
            day_start_ms(NOW) - 2 * DAY_MS + HOUR_MS,
            usage(1, 1, 1),
        )];
        let week = series(TokenRange::Days7, NOW, &events);
        assert_eq!(week.len(), 7);
        assert_eq!(week[4].usage, Some(usage(1, 1, 1)));
        assert_eq!(week[3].usage, None);
        let month = series(TokenRange::Days30, NOW, &events);
        assert_eq!(month.len(), 30);
        assert_eq!(month[27].usage, Some(usage(1, 1, 1)));
    }

    #[test]
    fn sparklines_are_fourteen_days_each_family() {
        let events = vec![
            event("s", "/a", "m", NOW - 1_000, usage(5, 6, 7)),
            event(
                "s",
                "/a",
                "m",
                day_start_ms(NOW) - 13 * DAY_MS + 1,
                usage(1, 1, 1),
            ),
        ];
        let lines = sparklines(NOW, &events);
        assert_eq!(lines.uncached_in.len(), 14);
        assert_eq!(lines.output.len(), 14);
        assert_eq!(lines.cache_read.len(), 14);
        assert_eq!(lines.requests.len(), 14);
        assert_eq!(lines.uncached_in[13], 5);
        assert_eq!(lines.uncached_in[0], 1);
        assert_eq!(lines.requests[0], 1);
    }

    #[test]
    fn distro_share_denominator_is_whole_window_not_topn() {
        let mut events = Vec::new();
        // 9 个项目，每个 100 token；Top 8 之后仍留 1 个非零分母项。
        for index in 0..9 {
            events.push(event(
                &format!("s{index}"),
                &format!("/work/project-{index}"),
                "m",
                NOW - 1_000,
                usage(100, 0, 0),
            ));
        }
        let (rows, summary) = distro(
            &events,
            windows::window(TokenRange::Today, NOW),
            TokenDimension::Project,
            &crate::token::cost::PriceTable::embedded(),
        );
        assert_eq!(rows.len(), 8);
        assert_eq!(summary.usage.total(), 900);
        assert_eq!(summary.requests, 9);
        assert_eq!(summary.sessions, 9);
        let top_share = rows[0].share;
        assert!(
            (top_share - 100.0 / 900.0).abs() < 1e-12,
            "分母应为窗口全部合计"
        );
        let top_sum: u64 = rows.iter().map(|row| row.usage.total()).sum();
        assert_eq!(top_sum, 800);
        assert_eq!(rows[0].label, "project-0");
    }

    #[test]
    fn distro_sorts_desc_and_labels_model_by_name() {
        let events = vec![
            event("s1", "/w/a", "deepseek-flash", NOW - 1_000, usage(10, 0, 0)),
            event("s2", "/w/b", "deepseek-pro", NOW - 1_000, usage(90, 0, 0)),
        ];
        let (rows, _) = distro(
            &events,
            windows::window(TokenRange::Today, NOW),
            TokenDimension::Model,
            &crate::token::cost::PriceTable::embedded(),
        );
        assert_eq!(rows[0].label, "deepseek-pro");
        assert_eq!(rows[1].label, "deepseek-flash");
        assert_eq!(rows[0].color_index, 0);
        assert_eq!(rows[1].color_index, 1);
    }

    #[test]
    fn snapshot_previous_uses_previous_window_totals() {
        let today = day_start_ms(NOW);
        let events = vec![
            event("s1", "/a", "m", today + HOUR_MS, usage(100, 0, 0)),
            event("s2", "/a", "m", today - DAY_MS + HOUR_MS, usage(50, 0, 0)),
        ];
        let snap = snapshot(TokenRange::Today, TokenDimension::Project, NOW, &events);
        assert_eq!(snap.totals.requests, 1);
        assert_eq!(snap.previous.requests, 1);
        assert_eq!(snap.previous.usage.uncached_in, 50);
        // 未缓存输入非 0、缓存读为 0 → 命中率是精确的 0.0，不是 None
        assert_eq!(snap.cache_hit_rate, Some(0.0));
        assert_eq!(snap.series.len(), 24);
        assert_eq!(snap.previous_series.len(), 24);
        assert_eq!(snap.sparklines.requests.len(), 14);
        assert_eq!(snap.range, "today");
        assert_eq!(snap.dimension, "project");
    }

    #[test]
    fn empty_window_keeps_none_instead_of_zero() {
        let snap = snapshot(TokenRange::Days7, TokenDimension::Model, NOW, &[]);
        assert_eq!(snap.totals.requests, 0);
        assert_eq!(snap.cache_hit_rate, None);
        assert!(snap.series.iter().all(|bucket| bucket.usage.is_none()));
        assert!(snap.distro.is_empty());
        assert_eq!(snap.summary.sessions, 0);
    }
}
