//! 5 小时滚动窗口：整点对齐的块、块内逐小时、近 30 分钟 burn rate 与块结束预测。
//!
//! 口径说明（与 ccusage 的区别见 `docs/m13-token/blocks.md`）：
//! - 块按**本地时间** 00 / 05 / 10 / 15 / 20 起算，每块 5 小时，与数据何时开始无关；
//! - 这是通用滚动窗口，不是 Claude 订阅的计费块（DSH 没有 5h 计费块，ccusage blocks 对 DSH 直接不支持）；
//! - 没有数据一律 `None`（UI 显示「—」），不补 0。

use serde::{Deserialize, Serialize};

use crate::token::cost::PriceTable;
use crate::token::model::{TokenEvent, TokenUsage};
use crate::token::windows::{self, Window, HOUR_MS, TZ_OFFSET_MS};

/// 每块小时数。
pub const BLOCK_HOURS: i64 = 5;
/// 块长。
pub const BLOCK_MS: i64 = BLOCK_HOURS * HOUR_MS;
/// burn rate 取样窗口：近 30 分钟。
pub const BURN_WINDOW_MS: i64 = 30 * 60_000;

/// 所在 5 小时块的起点（本地时间整点对齐）。
pub fn block_start_ms(ts_ms: i64) -> i64 {
    let local = ts_ms.saturating_add(TZ_OFFSET_MS);
    local - local.rem_euclid(BLOCK_MS) - TZ_OFFSET_MS
}

/// 所在 5 小时块的终点（开区间）。
pub fn block_end_ms(ts_ms: i64) -> i64 {
    block_start_ms(ts_ms).saturating_add(BLOCK_MS)
}

/// 「HH:00」。
fn hour_slot_label(ts_ms: i64) -> String {
    format!("{}:00", windows::hour_label(ts_ms))
}

/// 块标题：跨零点时标「次日」。
pub fn block_label(start_ms: i64, end_ms: i64) -> String {
    let crosses_midnight = windows::day_start_ms(start_ms) != windows::day_start_ms(end_ms - 1);
    let next = if crosses_midnight { "次日 " } else { "" };
    format!(
        "{}–{next}{}",
        hour_slot_label(start_ms),
        hour_slot_label(end_ms)
    )
}

/// 块内单个小时格。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct TokenBlockHour {
    pub label: String,
    pub start_ms: i64,
    /// 该小时无事件 → `None`（不补 0）。
    pub usage: Option<TokenUsage>,
    /// 该小时没有可定价事件 → `None`。
    pub cost: Option<f64>,
}

/// 一个块（或上一块）的合计。
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct TokenBlockTotals {
    pub usage: TokenUsage,
    pub requests: u64,
    pub sessions: u64,
    /// 块内已定价事件的金额；全部未定价 → `None`。
    pub cost: Option<f64>,
}

/// 5 小时窗口整卡载荷。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct TokenBlockReport {
    pub start_ms: i64,
    pub end_ms: i64,
    pub label: String,
    pub elapsed_ms: i64,
    pub remaining_ms: i64,
    pub totals: TokenBlockTotals,
    /// 上一个整块的合计（同期对照用）。
    pub previous: Option<TokenBlockTotals>,
    pub hours: Vec<TokenBlockHour>,
    /// burn rate 实际覆盖的时长（块刚开始时不足 30 分钟）。
    pub burn_window_ms: i64,
    /// 近 30 分钟 token/min；窗口内无事件 → `None`。
    pub burn_tokens_per_min: Option<f64>,
    /// 近 30 分钟金额折算到每小时；无可定价事件 → `None`。
    pub burn_cost_per_hour: Option<f64>,
    /// 按近 30 分钟速率外推到块结束的总 token。
    pub projected_tokens: Option<f64>,
    /// 按近 30 分钟速率外推到块结束的总金额。
    pub projected_cost: Option<f64>,
    /// 块内未定价事件数（金额未计入）。
    pub unpriced_events: u64,
}

struct Acc {
    usage: TokenUsage,
    requests: u64,
    sessions: std::collections::HashSet<String>,
    cost: f64,
    priced: u64,
    unpriced: u64,
}

impl Acc {
    fn new() -> Self {
        Self {
            usage: TokenUsage::default(),
            requests: 0,
            sessions: std::collections::HashSet::new(),
            cost: 0.0,
            priced: 0,
            unpriced: 0,
        }
    }

    fn push(&mut self, table: &PriceTable, event: &TokenEvent) {
        self.usage.add(&event.usage);
        self.requests = self.requests.saturating_add(1);
        self.sessions.insert(event.session_id.clone());
        match table.cost(&event.model, &event.usage) {
            Some(amounts) => {
                self.cost += amounts.total;
                self.priced = self.priced.saturating_add(1);
            }
            None => self.unpriced = self.unpriced.saturating_add(1),
        }
    }

    fn totals(&self) -> TokenBlockTotals {
        TokenBlockTotals {
            usage: self.usage,
            requests: self.requests,
            sessions: self.sessions.len() as u64,
            cost: (self.priced > 0).then_some(self.cost),
        }
    }
}

/// 当前块报告：`now_ms` 决定「当前块」与 burn rate 取样窗口。
pub fn report(table: &PriceTable, now_ms: i64, events: &[TokenEvent]) -> TokenBlockReport {
    let start_ms = block_start_ms(now_ms);
    let end_ms = start_ms.saturating_add(BLOCK_MS);
    let previous_window = Window {
        start_ms: start_ms - BLOCK_MS,
        end_ms: start_ms,
    };
    let block = Window { start_ms, end_ms };

    let mut current = Acc::new();
    let mut previous = Acc::new();
    let mut hours: Vec<Acc> = (0..BLOCK_HOURS).map(|_| Acc::new()).collect();
    let burn_start = (now_ms - BURN_WINDOW_MS).max(start_ms);
    let mut burn = Acc::new();

    for event in events {
        if block.contains(event.ts_ms) {
            current.push(table, event);
            let slot = ((event.ts_ms - start_ms) / HOUR_MS) as usize;
            if let Some(hour) = hours.get_mut(slot) {
                hour.push(table, event);
            }
        } else if previous_window.contains(event.ts_ms) {
            previous.push(table, event);
        }
        if event.ts_ms >= burn_start && event.ts_ms < now_ms {
            burn.push(table, event);
        }
    }

    let burn_window_ms = (now_ms - burn_start).max(0);
    let burn_tokens_per_min = (burn.requests > 0 && burn_window_ms > 0)
        .then_some(burn.usage.total() as f64 / (burn_window_ms as f64 / 60_000.0));
    let burn_cost_per_hour = (burn.priced > 0 && burn_window_ms > 0)
        .then_some(burn.cost / (burn_window_ms as f64 / 3_600_000.0));
    let remaining_ms = (end_ms - now_ms).max(0);
    let remaining_min = remaining_ms as f64 / 60_000.0;
    let projected_tokens =
        burn_tokens_per_min.map(|rate| current.usage.total() as f64 + rate * remaining_min);
    let projected_cost = match (burn_cost_per_hour, current.totals().cost) {
        (Some(rate), Some(used)) => Some(used + rate * remaining_min / 60.0),
        _ => None,
    };

    let hour_cells = hours
        .into_iter()
        .enumerate()
        .map(|(index, acc)| {
            let start = start_ms + index as i64 * HOUR_MS;
            TokenBlockHour {
                label: hour_slot_label(start),
                start_ms: start,
                usage: (acc.requests > 0).then_some(acc.usage),
                cost: (acc.priced > 0).then_some(acc.cost),
            }
        })
        .collect();

    TokenBlockReport {
        start_ms,
        end_ms,
        label: block_label(start_ms, end_ms),
        elapsed_ms: (now_ms - start_ms).max(0),
        remaining_ms,
        totals: current.totals(),
        previous: (previous.requests > 0).then(|| previous.totals()),
        hours: hour_cells,
        burn_window_ms,
        burn_tokens_per_min,
        burn_cost_per_hour,
        projected_tokens,
        projected_cost,
        unpriced_events: current.unpriced,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::token::cost::PriceTable;
    use crate::token::windows::{day_start_ms, DAY_MS};

    /// 2026-12-13 20:08:58 +08:00
    const NOW: i64 = 1_797_163_738_000;

    fn event(
        model: &str,
        ts_ms: i64,
        uncached_in: u64,
        cache_read: u64,
        output: u64,
    ) -> TokenEvent {
        TokenEvent {
            session_id: "s1".to_string(),
            cwd: "/w/a".to_string(),
            provider: "deepseek-account".to_string(),
            model: model.to_string(),
            ts_ms,
            usage: TokenUsage {
                uncached_in,
                output,
                cache_read,
                cache_write: 0,
            },
        }
    }

    fn close(left: f64, right: f64) {
        assert!((left - right).abs() < 1e-9, "{left} != {right}");
    }

    #[test]
    fn block_start_is_local_five_hour_grid() {
        let start = block_start_ms(NOW);
        // 整点对齐 + 5 小时整除（加回时区偏移后落格）
        assert_eq!(start % HOUR_MS, 0);
        assert_eq!((start + TZ_OFFSET_MS).rem_euclid(BLOCK_MS), 0);
        assert!(start <= NOW && NOW < start + BLOCK_MS);
        assert_eq!(block_end_ms(NOW), start + BLOCK_MS);
        assert_eq!(block_start_ms(start), start);
        assert_eq!(block_start_ms(start - 1), start - BLOCK_MS);
        // 同一块内任意时刻起点一致
        assert_eq!(block_start_ms(start + 3 * HOUR_MS), start);
    }

    #[test]
    fn block_label_marks_next_day_when_crossing_midnight() {
        let start = block_start_ms(NOW);
        assert_eq!(block_label(start, start + BLOCK_MS), "20:00–次日 01:00");
        let morning = day_start_ms(NOW) + 5 * HOUR_MS;
        assert_eq!(block_label(morning, morning + BLOCK_MS), "05:00–10:00");
    }

    #[test]
    fn report_sums_current_block_and_each_hour() {
        let table = PriceTable::embedded();
        let start = block_start_ms(NOW);
        let events = vec![
            event("deepseek-flash", start + HOUR_MS + 5, 1_000_000, 0, 0),
            event("deepseek-flash", start + 3 * HOUR_MS, 0, 1_000_000, 0),
            // 上一块：只进 previous
            event("deepseek-flash", start - HOUR_MS, 100, 0, 0),
            // 下一块：都不算
            event("deepseek-flash", start + BLOCK_MS, 100, 0, 0),
        ];
        let report = report(&table, NOW, &events);
        assert_eq!(report.start_ms, start);
        assert_eq!(report.label, "20:00–次日 01:00");
        assert_eq!(report.elapsed_ms, NOW - start);
        assert_eq!(report.remaining_ms, start + BLOCK_MS - NOW);
        assert_eq!(report.totals.requests, 2);
        assert_eq!(report.totals.usage.uncached_in, 1_000_000);
        assert_eq!(report.totals.usage.cache_read, 1_000_000);
        assert_eq!(report.totals.sessions, 1);
        close(report.totals.cost.unwrap(), 0.15 + 0.003);
        assert_eq!(report.unpriced_events, 0);

        assert_eq!(report.hours.len(), BLOCK_HOURS as usize);
        assert_eq!(report.hours[1].usage.unwrap().uncached_in, 1_000_000);
        assert_eq!(report.hours[2].usage, None);
        assert_eq!(report.hours[3].usage.unwrap().cache_read, 1_000_000);
        close(report.hours[3].cost.unwrap(), 0.003);

        let previous = report.previous.expect("上一块有数据");
        assert_eq!(previous.usage.uncached_in, 100);
    }

    #[test]
    fn empty_block_keeps_none_for_rates_and_projection() {
        let table = PriceTable::embedded();
        let report = report(&table, NOW, &[]);
        assert_eq!(report.totals.requests, 0);
        assert_eq!(report.totals.usage.total(), 0);
        assert_eq!(report.totals.cost, None);
        assert_eq!(report.previous, None);
        assert_eq!(report.burn_tokens_per_min, None);
        assert_eq!(report.burn_cost_per_hour, None);
        assert_eq!(report.projected_tokens, None);
        assert_eq!(report.projected_cost, None);
        assert!(report.hours.iter().all(|hour| hour.usage.is_none()));
    }

    #[test]
    fn burn_rate_only_covers_last_thirty_minutes() {
        let table = PriceTable::embedded();
        // 块开始 40 分钟：取样窗口 = [now-30min, now) = 块内第 10–40 分钟
        let now = block_start_ms(NOW) + 40 * 60_000;
        let events = vec![
            // 块内第 5 分钟（35 分钟前）：块合计算它，burn rate 不算
            event(
                "deepseek-flash",
                block_start_ms(NOW) + 5 * 60_000,
                1_000_000,
                0,
                0,
            ),
            // 20 分钟前：进入取样窗口
            event("deepseek-flash", now - 20 * 60_000, 600_000, 0, 0),
        ];
        let report = report(&table, now, &events);
        assert_eq!(report.totals.requests, 2);
        assert_eq!(report.burn_window_ms, BURN_WINDOW_MS);
        close(report.burn_tokens_per_min.unwrap(), 600_000.0 / 30.0);
        // 取样窗口内 600k × 0.15/M = 0.09 USD，折每小时 0.18
        close(report.burn_cost_per_hour.unwrap(), 0.18);
        // 已用 1.6M + 20k/min × 剩余分钟数
        let remaining_min = report.remaining_ms as f64 / 60_000.0;
        close(
            report.projected_tokens.unwrap(),
            1_600_000.0 + 20_000.0 * remaining_min,
        );
        close(
            report.projected_cost.unwrap(),
            0.24 + 0.18 * remaining_min / 60.0,
        );
    }

    #[test]
    fn block_with_data_but_no_recent_traffic_has_no_burn_rate() {
        let table = PriceTable::embedded();
        let start = block_start_ms(NOW);
        // 块内第 2 分钟有数据，但 38 分钟后的现在已超出 30 分钟取样窗口
        let events = vec![event("deepseek-flash", start + 2 * 60_000, 500, 0, 0)];
        let report = report(&table, start + 40 * 60_000, &events);
        assert_eq!(report.totals.requests, 1);
        assert_eq!(report.burn_tokens_per_min, None);
        assert_eq!(report.projected_tokens, None);
    }

    #[test]
    fn burn_window_is_clipped_to_block_start() {
        let table = PriceTable::embedded();
        let start = block_start_ms(NOW);
        let events = vec![event("deepseek-flash", start + 60_000, 60_000, 0, 0)];
        // 块刚开始 5 分钟：取样窗口 = 块起点到 now
        let now = start + 5 * 60_000;
        let report = report(&table, now, &events);
        assert_eq!(report.burn_window_ms, 5 * 60_000);
        close(report.burn_tokens_per_min.unwrap(), 60_000.0 / 5.0);
    }

    #[test]
    fn unpriced_models_do_not_inflate_block_cost() {
        let table = PriceTable::embedded();
        let events = vec![
            event("deepseek-v4.1-flash-eco", NOW - 60_000, 1_000_000, 0, 0),
            event("deepseek-flash", NOW - 60_000, 1_000_000, 0, 0),
        ];
        let report = report(&table, NOW, &events);
        assert_eq!(report.unpriced_events, 1);
        close(report.totals.cost.unwrap(), 0.15);
        assert_eq!(report.totals.requests, 2);
    }

    #[test]
    fn blocks_tile_without_gaps_and_drift_by_day() {
        let mut cursor = block_start_ms(NOW);
        for _ in 0..12 {
            assert_eq!((cursor + TZ_OFFSET_MS).rem_euclid(BLOCK_MS), 0);
            let next = block_start_ms(cursor + BLOCK_MS);
            assert_eq!(next, cursor + BLOCK_MS, "相邻块必须首尾相接");
            cursor = next;
        }
        // 24h 不是 5h 的整数倍：块起点逐日漂移，这是「整点对齐的固定网格」的必然结果
        assert_ne!(block_start_ms(NOW), block_start_ms(NOW + DAY_MS));
        assert_eq!(day_start_ms(NOW), day_start_ms(NOW + DAY_MS) - DAY_MS);
    }
}
