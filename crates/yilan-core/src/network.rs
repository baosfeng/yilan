//! 网络快照与纯差分逻辑。
//!
//! 这里只放「给定两次读数能算出来的东西」：速率、当日累计、进程 Top N。
//! 读数从哪来（sysinfo / 平台命令）由 `yilan-metrics` 负责。

use serde::{Deserialize, Serialize};

/// 网络页与菜单栏共用的一次网络采样。
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct NetworkSnapshot {
    /// 下行速率，字节/秒
    pub rx_rate: f64,
    /// 上行速率，字节/秒
    pub tx_rate: f64,
    /// 当日累计下行字节（本地零点重置）
    pub today_rx: u64,
    /// 当日累计上行字节（本地零点重置）
    pub today_tx: u64,
    /// 进程 Top N（按本周期流量降序）；平台拿不到时为空
    pub top_processes: Vec<ProcessTraffic>,
    /// Wi-Fi 链路；未关联或平台不支持时为 None
    pub wifi: Option<WifiLink>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ProcessTraffic {
    pub pid: u32,
    pub name: String,
    /// 本周期下行速率，字节/秒
    pub rx: u64,
    /// 本周期上行速率，字节/秒
    pub tx: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct WifiLink {
    pub ssid: String,
    /// dBm，越接近 0 越强
    pub rssi: i32,
    pub channel: u32,
    pub tx_rate_mbps: f64,
}

/// Top 进程条数。
pub const TOP_PROCESS_LIMIT: usize = 10;

/// 接口累计字节（单调递增）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ByteCounters {
    pub rx: u64,
    pub tx: u64,
}

/// 两次累计读数之间的速率（字节/秒）。计数器回绕按 0 处理，不出现下溢。
pub fn rate_between(prev: ByteCounters, now: ByteCounters, dt_ms: u64) -> (f64, f64) {
    if dt_ms == 0 {
        return (0.0, 0.0);
    }
    let dt = dt_ms as f64 / 1000.0;
    let rx = now.rx.saturating_sub(prev.rx) as f64 / dt;
    let tx = now.tx.saturating_sub(prev.tx) as f64 / dt;
    (rx, tx)
}

/// 同周期内的字节增量（当日累计用，与时间无关）。
pub fn delta_between(prev: ByteCounters, now: ByteCounters) -> ByteCounters {
    ByteCounters {
        rx: now.rx.saturating_sub(prev.rx),
        tx: now.tx.saturating_sub(prev.tx),
    }
}

/// 进程级累计读数。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessCounters {
    pub pid: u32,
    pub name: String,
    pub rx: u64,
    pub tx: u64,
}

/// 进程级差分 → 本周期速率 Top N（按 rx+tx 降序，同值按 pid 升序）。
///
/// 新出现的进程没有基线，本期按 0 速率处理（不塞假数据）；拿不到任何读数时返回空表。
pub fn top_process_rates(
    prev: &[ProcessCounters],
    now: &[ProcessCounters],
    dt_ms: u64,
) -> Vec<ProcessTraffic> {
    if now.is_empty() || dt_ms == 0 {
        return Vec::new();
    }
    let dt = dt_ms as f64 / 1000.0;
    let mut rows: Vec<ProcessTraffic> = now
        .iter()
        .filter_map(|cur| {
            let before = prev.iter().find(|p| p.pid == cur.pid)?;
            let rx = cur.rx.saturating_sub(before.rx) as f64 / dt;
            let tx = cur.tx.saturating_sub(before.tx) as f64 / dt;
            if rx <= 0.0 && tx <= 0.0 {
                return None;
            }
            Some(ProcessTraffic {
                pid: cur.pid,
                name: cur.name.clone(),
                rx: rx.round() as u64,
                tx: tx.round() as u64,
            })
        })
        .collect();
    rows.sort_by(|a, b| (b.rx + b.tx).cmp(&(a.rx + a.tx)).then(a.pid.cmp(&b.pid)));
    rows.truncate(TOP_PROCESS_LIMIT);
    rows
}

/// 当日累计；本地日序号一变就清零重来。
#[derive(Clone, Copy, Debug)]
pub struct DayTotals {
    day: i64,
    rx: u64,
    tx: u64,
}

impl Default for DayTotals {
    fn default() -> Self {
        Self {
            day: i64::MIN,
            rx: 0,
            tx: 0,
        }
    }
}

impl DayTotals {
    pub fn new() -> Self {
        Self::default()
    }

    /// 推进一次采样：日序号不同则先清零再加本周期增量，返回当日累计。
    pub fn observe(&mut self, day_index: i64, rx_delta: u64, tx_delta: u64) -> (u64, u64) {
        if self.day != day_index {
            self.day = day_index;
            self.rx = 0;
            self.tx = 0;
        }
        self.rx = self.rx.saturating_add(rx_delta);
        self.tx = self.tx.saturating_add(tx_delta);
        (self.rx, self.tx)
    }

    pub fn totals(&self) -> (u64, u64) {
        (self.rx, self.tx)
    }
}

/// 本地日序号：UTC 秒 + 时区偏移，再按一天取整。
pub fn local_day_index(unix_secs: i64, utc_offset_secs: i64) -> i64 {
    (unix_secs + utc_offset_secs).div_euclid(86_400)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counters(rx: u64, tx: u64) -> ByteCounters {
        ByteCounters { rx, tx }
    }

    #[test]
    fn rate_uses_delta_over_time() {
        let (rx, tx) = rate_between(counters(1_000, 500), counters(3_000, 1_500), 1_000);
        assert!((rx - 2_000.0).abs() < 0.01);
        assert!((tx - 1_000.0).abs() < 0.01);
        assert!(rx > 0.0 && tx > 0.0);
    }

    #[test]
    fn rate_handles_zero_dt_and_counter_reset() {
        assert_eq!(
            rate_between(counters(0, 0), counters(9_999, 9_999), 0),
            (0.0, 0.0)
        );
        assert_eq!(
            rate_between(counters(9_000, 9_000), counters(10, 10), 1_000),
            (0.0, 0.0)
        );
    }

    #[test]
    fn delta_never_underflows() {
        let d = delta_between(counters(9_000, 10), counters(10, 20));
        assert_eq!(d, counters(0, 10));
    }

    #[test]
    fn today_totals_reset_across_midnight() {
        let mut totals = DayTotals::new();
        assert_eq!(totals.observe(100, 1_000, 200), (1_000, 200));
        assert_eq!(totals.observe(100, 500, 100), (1_500, 300));
        // 本地日序号翻篇：先清零，再加本周期增量
        assert_eq!(totals.observe(101, 7, 3), (7, 3));
        assert_eq!(totals.totals(), (7, 3));
    }

    #[test]
    fn local_day_index_follows_utc_offset() {
        // 2026-12-13T16:00:00Z 恰好是东八区的 2026-12-14 00:00
        const LOCAL_MIDNIGHT: i64 = 1_797_177_600;
        let east8 = 8 * 3_600;
        assert_eq!(
            local_day_index(LOCAL_MIDNIGHT, east8) - local_day_index(LOCAL_MIDNIGHT - 1, east8),
            1
        );
        // 同一时刻在 UTC 仍属同一天，要到 24:00Z 才翻篇
        assert_eq!(
            local_day_index(LOCAL_MIDNIGHT, 0),
            local_day_index(LOCAL_MIDNIGHT - 1, 0)
        );
        // 东八区一天之内（本地 00:00 到 23:59:59）日序号不变
        assert_eq!(
            local_day_index(LOCAL_MIDNIGHT, east8),
            local_day_index(LOCAL_MIDNIGHT + 86_399, east8)
        );
    }

    fn count(pid: u32, name: &str, rx: u64, tx: u64) -> ProcessCounters {
        ProcessCounters {
            pid,
            name: name.to_string(),
            rx,
            tx,
        }
    }

    #[test]
    fn top_processes_sorted_truncated_and_dropped() {
        let prev: Vec<ProcessCounters> = (1..=12).map(|pid| count(pid, "p", 0, 0)).collect();
        let now: Vec<ProcessCounters> = (1..=12)
            .map(|pid| count(pid, "p", pid as u64 * 1_000, 0))
            .chain([count(99, "new", 5_000, 5_000)])
            .collect();

        let top = top_process_rates(&prev, &now, 1_000);
        assert_eq!(top.len(), TOP_PROCESS_LIMIT);
        assert_eq!(top[0].pid, 12, "流量最大的进程应排第一");
        assert!(top
            .windows(2)
            .all(|w| w[0].rx + w[0].tx >= w[1].rx + w[1].tx));
        // 没有基线的进程不进榜（不塞假 0 也不塞全量）
        assert!(top.iter().all(|p| p.pid != 99));
    }

    #[test]
    fn top_processes_degrade_to_empty() {
        assert!(top_process_rates(&[], &[], 1_000).is_empty());
        assert!(top_process_rates(&[count(1, "p", 0, 0)], &[], 1_000).is_empty());
        let now = [count(1, "p", 1_000, 1_000)];
        assert!(
            top_process_rates(&now, &now, 0).is_empty(),
            "零间隔不出速率"
        );
    }
}
