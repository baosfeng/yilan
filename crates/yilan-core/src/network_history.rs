//! 进程级网络历史（M16.4）：每拍增量、窗口聚合、降采样与 CSV。
//!
//! 口径见 `docs/m16/m164-net-history.md` §1–2.3：存每拍差分后的字节增量（非累计值），
//! 首拍 / 新 PID 无前值不写，零增量照写（表示该拍无流量）。

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::network::ProcessCounters;

/// 进程级网络历史保留期：固定 1 小时。
pub const NETWORK_HISTORY_RETENTION_MS: u64 = 3_600_000;
/// 查询窗口默认 60 分钟，合法范围 1..=60 分钟。
pub const NETWORK_HISTORY_DEFAULT_MINUTES: u32 = 60;
pub const NETWORK_HISTORY_MIN_MINUTES: u32 = 1;
pub const NETWORK_HISTORY_MAX_MINUTES: u32 = 60;
/// 每序列最多点数；桶宽下限 5s。
pub const NETWORK_SERIES_MAX_POINTS: u64 = 300;
pub const NETWORK_SERIES_MIN_BUCKET_MS: u64 = 5_000;

/// 探针默认 / 允许的间隔（秒）：默认 5，clamp 3..=60。
pub const PROCESS_NET_DEFAULT_INTERVAL_SECS: i64 = 5;
pub const PROCESS_NET_MIN_INTERVAL_SECS: i64 = 3;
pub const PROCESS_NET_MAX_INTERVAL_SECS: i64 = 60;

pub const fn clamp_network_history_minutes(raw: i64) -> u32 {
    if raw < NETWORK_HISTORY_MIN_MINUTES as i64 {
        NETWORK_HISTORY_MIN_MINUTES
    } else if raw > NETWORK_HISTORY_MAX_MINUTES as i64 {
        NETWORK_HISTORY_MAX_MINUTES
    } else {
        raw as u32
    }
}

pub const fn clamp_process_net_interval_secs(raw: i64) -> i64 {
    if raw < PROCESS_NET_MIN_INTERVAL_SECS {
        PROCESS_NET_MIN_INTERVAL_SECS
    } else if raw > PROCESS_NET_MAX_INTERVAL_SECS {
        PROCESS_NET_MAX_INTERVAL_SECS
    } else {
        raw
    }
}

/// 序列降采样桶宽：`max(5s, ceil(span / 300))`，保证每序列 ≤300 点。
pub fn network_series_bucket_ms(minutes: u32) -> u64 {
    let minutes = u64::from(clamp_network_history_minutes(i64::from(minutes)));
    let span_ms = minutes * 60_000;
    span_ms
        .div_ceil(NETWORK_SERIES_MAX_POINTS)
        .max(NETWORK_SERIES_MIN_BUCKET_MS)
}

/// 单拍差分（per-PID，不合并 / 不截断；零增量保留）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessByteDelta {
    pub pid: u32,
    pub name: String,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
}

/// `network_history` 表的一行（落库 / 查询样本）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetworkHistorySample {
    pub ts_ms: u64,
    pub pid: u32,
    pub name: String,
    #[serde(default)]
    pub bundle: Option<String>,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
}

/// 窗口内 per-PID 聚合。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NetworkProcessSummary {
    pub pid: u32,
    pub name: String,
    #[serde(default)]
    pub bundle: Option<String>,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
    pub rx_bps: f64,
    pub tx_bps: f64,
    pub last_ts_ms: u64,
}

/// 窗口内同名合并聚合（复用 Top10 的「同名合并」口径）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NetworkAppSummary {
    pub name: String,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
    pub rx_bps: f64,
    pub tx_bps: f64,
    pub process_count: u32,
    pub last_ts_ms: u64,
}

/// 选中进程 / 应用的降采样桶。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NetworkSeriesPoint {
    pub ts_ms: u64,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
    pub rx_bps: f64,
    pub tx_bps: f64,
}

/// `network_process_history` 命令 / `--cli network --json` 返回体。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct NetworkProcessHistory {
    pub minutes: u32,
    pub from_ms: u64,
    pub to_ms: u64,
    pub bucket_ms: u64,
    #[serde(default)]
    pub processes: Vec<NetworkProcessSummary>,
    #[serde(default)]
    pub apps: Vec<NetworkAppSummary>,
    #[serde(default)]
    pub series: Vec<NetworkSeriesPoint>,
}

/// 每拍差分：仅对上一帧也存在的 pid 做 saturating 差分；新 pid 无基线跳过；零增量保留。
pub fn process_byte_deltas(
    prev: &[ProcessCounters],
    now: &[ProcessCounters],
) -> Vec<ProcessByteDelta> {
    let mut deltas = Vec::new();
    for cur in now {
        let Some(before) = prev.iter().find(|p| p.pid == cur.pid) else {
            continue;
        };
        deltas.push(ProcessByteDelta {
            pid: cur.pid,
            name: cur.name.clone(),
            rx_bytes: cur.rx.saturating_sub(before.rx),
            tx_bytes: cur.tx.saturating_sub(before.tx),
        });
    }
    deltas
}

/// 最近一个有数据桶的累计值。
#[derive(Default)]
struct LatestBucket {
    index: Option<u64>,
    rx_bytes: u64,
    tx_bytes: u64,
}

impl LatestBucket {
    fn add(&mut self, index: u64, rx_bytes: u64, tx_bytes: u64) {
        match self.index {
            Some(current) if current > index => {}
            Some(current) if current == index => {
                self.rx_bytes = self.rx_bytes.saturating_add(rx_bytes);
                self.tx_bytes = self.tx_bytes.saturating_add(tx_bytes);
            }
            _ => {
                self.index = Some(index);
                self.rx_bytes = rx_bytes;
                self.tx_bytes = tx_bytes;
            }
        }
    }

    fn rates(&self, bucket_ms: u64) -> (f64, f64) {
        if self.index.is_none() {
            return (0.0, 0.0);
        }
        (
            bytes_per_second(self.rx_bytes, bucket_ms),
            bytes_per_second(self.tx_bytes, bucket_ms),
        )
    }
}

#[derive(Default)]
struct ProcessAcc {
    name: String,
    bundle: Option<String>,
    last_ts_ms: u64,
    rx_bytes: u64,
    tx_bytes: u64,
    latest: LatestBucket,
}

#[derive(Default)]
struct AppAcc {
    last_ts_ms: u64,
    rx_bytes: u64,
    tx_bytes: u64,
    pids: HashSet<u32>,
    latest: LatestBucket,
}

fn bytes_per_second(bytes: u64, bucket_ms: u64) -> f64 {
    if bucket_ms == 0 {
        return 0.0;
    }
    bytes as f64 * 1000.0 / bucket_ms as f64
}

/// 窗口聚合 + 降采样（纯函数，契约 §2.3）。
///
/// `pid` 优先；否则非空 `name` 按同名跨 PID 合并输出 series；都不选则 `series` 为空。
pub fn aggregate_network_history(
    rows: &[NetworkHistorySample],
    minutes: u32,
    now_ms: u64,
    pid: Option<u32>,
    name: Option<&str>,
) -> NetworkProcessHistory {
    let minutes = clamp_network_history_minutes(i64::from(minutes));
    let span_ms = u64::from(minutes) * 60_000;
    let from_ms = now_ms.saturating_sub(span_ms);
    let bucket_ms = network_series_bucket_ms(minutes);
    let slots = span_ms.div_ceil(bucket_ms).max(1);
    let name_filter = name.filter(|value| !value.is_empty());
    let mut processes: HashMap<u32, ProcessAcc> = HashMap::new();
    let mut apps: HashMap<String, AppAcc> = HashMap::new();
    let mut series_buckets: BTreeMap<u64, (u64, u64)> = BTreeMap::new();
    for row in rows {
        if row.ts_ms < from_ms || row.ts_ms > now_ms {
            continue;
        }
        let index = ((row.ts_ms - from_ms) / bucket_ms).min(slots - 1);
        let bucket_ts = from_ms + index * bucket_ms;
        let proc = processes.entry(row.pid).or_default();
        if row.ts_ms >= proc.last_ts_ms {
            proc.name = row.name.clone();
            proc.bundle = row.bundle.clone();
            proc.last_ts_ms = row.ts_ms;
        }
        proc.rx_bytes = proc.rx_bytes.saturating_add(row.rx_bytes);
        proc.tx_bytes = proc.tx_bytes.saturating_add(row.tx_bytes);
        proc.latest.add(index, row.rx_bytes, row.tx_bytes);
        let app = apps.entry(row.name.clone()).or_default();
        app.rx_bytes = app.rx_bytes.saturating_add(row.rx_bytes);
        app.tx_bytes = app.tx_bytes.saturating_add(row.tx_bytes);
        app.last_ts_ms = app.last_ts_ms.max(row.ts_ms);
        app.pids.insert(row.pid);
        app.latest.add(index, row.rx_bytes, row.tx_bytes);
        let selected = match pid {
            Some(target) => row.pid == target,
            None => name_filter.is_some_and(|target| row.name == target),
        };
        if selected {
            let entry = series_buckets.entry(bucket_ts).or_default();
            entry.0 = entry.0.saturating_add(row.rx_bytes);
            entry.1 = entry.1.saturating_add(row.tx_bytes);
        }
    }
    let mut process_rows: Vec<NetworkProcessSummary> = processes
        .into_iter()
        .map(|(pid, acc)| {
            let (rx_bps, tx_bps) = acc.latest.rates(bucket_ms);
            NetworkProcessSummary {
                pid,
                name: acc.name,
                bundle: acc.bundle,
                rx_bytes: acc.rx_bytes,
                tx_bytes: acc.tx_bytes,
                rx_bps,
                tx_bps,
                last_ts_ms: acc.last_ts_ms,
            }
        })
        .collect();
    process_rows.sort_by(|a, b| {
        (b.rx_bps + b.tx_bps)
            .total_cmp(&(a.rx_bps + a.tx_bps))
            .then_with(|| (b.rx_bytes + b.tx_bytes).cmp(&(a.rx_bytes + a.tx_bytes)))
            .then_with(|| a.pid.cmp(&b.pid))
    });
    let mut app_rows: Vec<NetworkAppSummary> = apps
        .into_iter()
        .map(|(name, acc)| {
            let (rx_bps, tx_bps) = acc.latest.rates(bucket_ms);
            NetworkAppSummary {
                name,
                rx_bytes: acc.rx_bytes,
                tx_bytes: acc.tx_bytes,
                rx_bps,
                tx_bps,
                process_count: acc.pids.len() as u32,
                last_ts_ms: acc.last_ts_ms,
            }
        })
        .collect();
    app_rows.sort_by(|a, b| {
        (b.rx_bps + b.tx_bps)
            .total_cmp(&(a.rx_bps + a.tx_bps))
            .then_with(|| (b.rx_bytes + b.tx_bytes).cmp(&(a.rx_bytes + a.tx_bytes)))
            .then_with(|| a.name.cmp(&b.name))
    });
    let series = series_buckets
        .into_iter()
        .map(|(ts_ms, (rx_bytes, tx_bytes))| NetworkSeriesPoint {
            ts_ms,
            rx_bytes,
            tx_bytes,
            rx_bps: bytes_per_second(rx_bytes, bucket_ms),
            tx_bps: bytes_per_second(tx_bytes, bucket_ms),
        })
        .collect();
    NetworkProcessHistory {
        minutes,
        from_ms,
        to_ms: now_ms,
        bucket_ms,
        processes: process_rows,
        apps: app_rows,
        series,
    }
}

/// CLI / 导出 CSV 表头（字段顺序冻结，新列只追加末尾）。
pub const NETWORK_CSV_HEADER: &str = "scope,pid,name,bundle,rx_bytes,tx_bytes,rx_bps,tx_bps";

/// CSV：表头 + process 行 + app 行；`\n` 分隔、末尾不带换行（由调用方补一个）。
pub fn network_csv(history: &NetworkProcessHistory) -> String {
    let mut out = String::from(NETWORK_CSV_HEADER);
    for row in &history.processes {
        out.push('\n');
        out.push_str(&csv_row(
            "process",
            &row.pid.to_string(),
            &row.name,
            row.bundle.as_deref().unwrap_or(""),
            row.rx_bytes,
            row.tx_bytes,
            row.rx_bps,
            row.tx_bps,
        ));
    }
    for row in &history.apps {
        out.push('\n');
        out.push_str(&csv_row(
            "app",
            "",
            &row.name,
            "",
            row.rx_bytes,
            row.tx_bytes,
            row.rx_bps,
            row.tx_bps,
        ));
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn csv_row(
    scope: &str,
    pid: &str,
    name: &str,
    bundle: &str,
    rx_bytes: u64,
    tx_bytes: u64,
    rx_bps: f64,
    tx_bps: f64,
) -> String {
    [
        scope.to_string(),
        pid.to_string(),
        csv_field(name),
        csv_field(bundle),
        rx_bytes.to_string(),
        tx_bytes.to_string(),
        rx_bps.to_string(),
        tx_bps.to_string(),
    ]
    .join(",")
}

fn csv_field(value: &str) -> String {
    if value.contains(',') || value.contains('"') || value.contains('\n') || value.contains('\r') {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::network::ProcessCounters;

    fn counters(pid: u32, name: &str, rx: u64, tx: u64) -> ProcessCounters {
        ProcessCounters {
            pid,
            name: name.to_string(),
            rx,
            tx,
        }
    }

    fn sample(
        ts_ms: u64,
        pid: u32,
        name: &str,
        rx_bytes: u64,
        tx_bytes: u64,
    ) -> NetworkHistorySample {
        NetworkHistorySample {
            ts_ms,
            pid,
            name: name.to_string(),
            bundle: None,
            rx_bytes,
            tx_bytes,
        }
    }

    #[test]
    fn byte_deltas_skip_new_pid_and_keep_zero_rows() {
        let prev = vec![
            counters(1, "Electron", 1_000, 500),
            counters(2, "Safari", 2_000, 2_000),
            counters(4, "gone", 50, 50),
        ];
        let now = vec![
            counters(1, "Electron", 1_500, 600),
            counters(2, "Safari", 1_000, 2_500),
            counters(3, "new", 9_999, 9_999),
        ];
        let deltas = process_byte_deltas(&prev, &now);
        assert_eq!(deltas.len(), 2, "新 pid 无基线跳过");
        assert_eq!(
            (deltas[0].pid, deltas[0].rx_bytes, deltas[0].tx_bytes),
            (1, 500, 100)
        );
        assert_eq!(
            (deltas[1].pid, deltas[1].rx_bytes, deltas[1].tx_bytes),
            (2, 0, 500),
            "回绕夹 0，零增量保留"
        );
        assert!(process_byte_deltas(&[], &now).is_empty());
    }

    #[test]
    fn aggregate_merges_same_name_and_selects_pid_or_name() {
        let now = 1_000_000u64;
        let from = now - 5 * 60_000;
        let rows = vec![
            sample(from + 1_000, 1, "Electron", 500, 100),
            sample(from + 2_000, 1, "Electron", 300, 0),
            sample(from + 1_000, 2, "Electron", 200, 50),
            sample(from + 2_000, 2, "Electron", 100, 10),
            sample(from + 6_000, 3, "Safari", 1_000, 2_000),
            sample(from - 1, 3, "Safari", 9_999, 9_999),
        ];
        let history = aggregate_network_history(&rows, 5, now, None, None);
        assert_eq!((history.minutes, history.bucket_ms), (5, 5_000));
        assert_eq!(history.from_ms, from);
        assert_eq!(history.processes.len(), 3);
        assert_eq!(history.processes[0].name, "Safari", "当前速率最高排第一");
        let pid_one = history.processes.iter().find(|row| row.pid == 1).unwrap();
        assert_eq!((pid_one.rx_bytes, pid_one.tx_bytes), (800, 100));
        assert_eq!((pid_one.rx_bps, pid_one.tx_bps), (160.0, 20.0));
        let electron = history
            .apps
            .iter()
            .find(|row| row.name == "Electron")
            .unwrap();
        assert_eq!(
            (electron.rx_bytes, electron.tx_bytes, electron.process_count),
            (1_100, 160, 2)
        );
        assert_eq!((electron.rx_bps, electron.tx_bps), (220.0, 32.0));
        assert!(history.series.is_empty(), "未选进程不返回曲线");

        let by_pid = aggregate_network_history(&rows, 5, now, Some(1), Some("Safari"));
        assert_eq!(by_pid.series.len(), 1, "pid 优先于 name");
        assert_eq!(by_pid.series[0].ts_ms, from);
        assert_eq!(
            (by_pid.series[0].rx_bytes, by_pid.series[0].tx_bytes),
            (800, 100)
        );
        assert_eq!(
            (by_pid.series[0].rx_bps, by_pid.series[0].tx_bps),
            (160.0, 20.0)
        );

        let by_name = aggregate_network_history(&rows, 5, now, None, Some("Electron"));
        assert_eq!(by_name.series.len(), 1);
        assert_eq!(
            (by_name.series[0].rx_bytes, by_name.series[0].tx_bytes),
            (1_100, 160)
        );
        assert_eq!(
            (by_name.series[0].rx_bps, by_name.series[0].tx_bps),
            (220.0, 32.0)
        );
    }

    #[test]
    fn series_downsample_keeps_point_budget_and_bucket_rates() {
        let now = 4_000_000u64;
        let from = now - 60 * 60_000;
        let rows: Vec<NetworkHistorySample> = (0..=720)
            .map(|i| sample(from + i * 5_000, 7, "node", 1_000, 500))
            .collect();
        let history = aggregate_network_history(&rows, 60, now, Some(7), None);
        assert_eq!(history.bucket_ms, 12_000);
        assert_eq!(history.series.len(), 300, "60 分钟降采样到 ≤300 点");
        assert!(history.series.windows(2).all(|w| w[0].ts_ms < w[1].ts_ms));
        let total_rx: u64 = history.series.iter().map(|p| p.rx_bytes).sum();
        assert_eq!(
            total_rx, 721_000,
            "窗口内全部行都被计入（含 now 与 from 端点）"
        );
        let first = &history.series[0];
        assert_eq!(first.ts_ms, from);
        assert_eq!(first.rx_bytes, 3_000, "0/5/10s 三行落在首个 12s 桶");
        assert_eq!(first.rx_bps, 3_000.0 * 1000.0 / 12_000.0);
        assert!(history
            .series
            .iter()
            .all(|p| (p.rx_bps - p.rx_bytes as f64 * 1000.0 / 12_000.0).abs() < 1e-9));
    }

    #[test]
    fn minutes_and_interval_are_clamped() {
        assert_eq!(clamp_network_history_minutes(i64::MIN), 1);
        assert_eq!(clamp_network_history_minutes(0), 1);
        assert_eq!(clamp_network_history_minutes(60), 60);
        assert_eq!(clamp_network_history_minutes(61), 60);
        assert_eq!(network_series_bucket_ms(5), 5_000);
        assert_eq!(network_series_bucket_ms(60), 12_000);
        assert_eq!(clamp_process_net_interval_secs(i64::MIN), 3);
        assert_eq!(clamp_process_net_interval_secs(0), 3);
        assert_eq!(clamp_process_net_interval_secs(5), 5);
        assert_eq!(clamp_process_net_interval_secs(61), 60);
        let history = aggregate_network_history(&[], 0, 120_000, None, None);
        assert_eq!(history.minutes, 1);
        assert_eq!(history.from_ms, 60_000, "窗口按 clamp 后分钟数计算");
        assert!(
            history.processes.is_empty() && history.apps.is_empty() && history.series.is_empty()
        );
    }

    #[test]
    fn csv_has_stable_header_two_scopes_and_escapes_names() {
        let now = 1_000_000u64;
        let from = now - 60_000;
        let rows = vec![
            sample(from, 1, "Weird, \"Name\"", 100, 200),
            sample(from, 2, "Safari", 300, 400),
        ];
        let history = aggregate_network_history(&rows, 1, now, None, None);
        let csv = network_csv(&history);
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(lines[0], NETWORK_CSV_HEADER);
        assert_eq!(
            lines.len(),
            1 + history.processes.len() + history.apps.len()
        );
        assert!(
            csv.contains("process,1,\"Weird, \"\"Name\"\"\",,100,200,"),
            "{csv}"
        );
        assert!(csv.contains("app,,Safari,,300,400,"), "{csv}");
        assert!(!csv.ends_with('\n'));
        let empty = aggregate_network_history(&[], 60, now, None, None);
        assert_eq!(network_csv(&empty), NETWORK_CSV_HEADER, "空表仅表头");
    }
}
