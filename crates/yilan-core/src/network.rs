//! 网络快照与纯差分逻辑。
//!
//! 这里只放「给定两次读数能算出来的东西」：速率、当日累计、进程 Top N。
//! 读数从哪来（sysinfo / 平台命令）由 `yilan-metrics` 负责。

use std::fs;
use std::io;
use std::path::Path;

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
    /// macOS 27 起未授权定位时系统返回 `<redacted>`，原样透传，不在 Rust 侧改写。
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
/// 只有上一帧里出现过的 pid 才算差分（新进程没有基线，本期按 0 速率处理）；
/// 拿不到任何读数时返回空表。
pub fn top_process_rates(
    prev: &[ProcessCounters],
    now: &[ProcessCounters],
    dt_ms: u64,
) -> Vec<ProcessTraffic> {
    if now.is_empty() || dt_ms == 0 {
        return Vec::new();
    }
    let dt = dt_ms as f64 / 1000.0;
    // 同名进程（Electron 子进程、Harness 多实例）合并成一行，否则榜单会被同名项占满。
    let mut by_name: std::collections::HashMap<String, (u64, u64, u32)> =
        std::collections::HashMap::new();
    for cur in now {
        let Some(before) = prev.iter().find(|p| p.pid == cur.pid) else {
            continue;
        };
        let rx = cur.rx.saturating_sub(before.rx) as f64 / dt;
        let tx = cur.tx.saturating_sub(before.tx) as f64 / dt;
        if rx <= 0.0 && tx <= 0.0 {
            continue;
        }
        let entry = by_name.entry(cur.name.clone()).or_insert((0, 0, cur.pid));
        entry.0 += rx.round() as u64;
        entry.1 += tx.round() as u64;
    }
    let mut rows: Vec<ProcessTraffic> = by_name
        .into_iter()
        .map(|(name, (rx, tx, pid))| ProcessTraffic { pid, name, rx, tx })
        .collect();
    rows.sort_by(|a, b| (b.rx + b.tx).cmp(&(a.rx + a.tx)).then(a.pid.cmp(&b.pid)));
    rows.truncate(TOP_PROCESS_LIMIT);
    rows
}

/// 当日流量基线，持久化在 `<config_dir>/yilan/traffic.json`。
///
/// 接口累计字节是「开机以来」，当日流量 = 当前累计 - 本日基线。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct TrafficBaseline {
    /// 本地日序号（见 `local_day_index`）
    pub date: i64,
    /// 参与累计的接口签名（排序后逗号连接），变化即重建基线
    pub iface: String,
    pub rx_base: u64,
    pub tx_base: u64,
}

impl TrafficBaseline {
    /// 读基线；文件缺失或内容损坏返回 None（视为首次运行）。
    pub fn load(path: &Path) -> Option<Self> {
        let text = fs::read_to_string(path).ok()?;
        serde_json::from_str(&text).ok()
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let text = serde_json::to_string_pretty(self).map_err(io::Error::other)?;
        fs::write(path, text)
    }
}

/// 一次「当日流量」判定结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DayTraffic {
    /// 应持久化的基线
    pub baseline: TrafficBaseline,
    /// 基线是否发生变化（首次运行 / 跨天 / 计数器归零 / 接口变化）
    pub baseline_changed: bool,
    pub rx: u64,
    pub tx: u64,
}

/// 判定当日流量：`当日 = 当前累计 - 基线`。
///
/// 以下情况重建基线（当日量归零，从当前累计重新计）：
/// - 没有基线（首次运行）
/// - 本地日序号变化（跨零点）
/// - 接口集合变化（插拔网卡 / VPN 上下线会改变求和口径）
/// - 累计值比基线小（重启后计数器归零 / 回绕）
pub fn resolve_day_traffic(
    stored: Option<&TrafficBaseline>,
    now: ByteCounters,
    day_index: i64,
    iface: &str,
) -> DayTraffic {
    let Some(base) = stored else {
        return rebuild_baseline(now, day_index, iface);
    };
    let stale = base.date != day_index
        || base.iface != iface
        || now.rx < base.rx_base
        || now.tx < base.tx_base;
    if stale {
        return rebuild_baseline(now, day_index, iface);
    }
    DayTraffic {
        baseline: base.clone(),
        baseline_changed: false,
        rx: now.rx - base.rx_base,
        tx: now.tx - base.tx_base,
    }
}

fn rebuild_baseline(now: ByteCounters, day_index: i64, iface: &str) -> DayTraffic {
    DayTraffic {
        baseline: TrafficBaseline {
            date: day_index,
            iface: iface.to_string(),
            rx_base: now.rx,
            tx_base: now.tx,
        },
        baseline_changed: true,
        rx: 0,
        tx: 0,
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

    #[test]
    fn today_traffic_accumulates_same_day() {
        let base = TrafficBaseline {
            date: 10,
            iface: "en0".to_string(),
            rx_base: 13_700_000,
            tx_base: 21_300_000,
        };
        let day = resolve_day_traffic(
            Some(&base),
            counters(13_700_000 + 4_096, 21_300_000 + 2_048),
            10,
            "en0",
        );
        assert_eq!((day.rx, day.tx), (4_096, 2_048));
        assert!(!day.baseline_changed);
        assert_eq!(day.baseline, base);
    }

    #[test]
    fn today_traffic_resets_across_midnight() {
        let base = TrafficBaseline {
            date: 10,
            iface: "en0".to_string(),
            rx_base: 1_000,
            tx_base: 500,
        };
        // 跨天：先按当前累计重建基线，当日量归零
        let first = resolve_day_traffic(Some(&base), counters(50_000, 60_000), 11, "en0");
        assert!(first.baseline_changed);
        assert_eq!((first.rx, first.tx), (0, 0));
        assert_eq!(first.baseline.date, 11);
        assert_eq!(
            (first.baseline.rx_base, first.baseline.tx_base),
            (50_000, 60_000)
        );
        // 跨天后的后续采样从新基线继续累加
        let later = resolve_day_traffic(Some(&first.baseline), counters(52_000, 61_000), 11, "en0");
        assert!(!later.baseline_changed);
        assert_eq!((later.rx, later.tx), (2_000, 1_000));
    }

    #[test]
    fn missing_or_broken_baseline_starts_at_zero() {
        let day = resolve_day_traffic(None, counters(13_700_000, 21_300_000), 10, "en0");
        assert!(day.baseline_changed);
        assert_eq!((day.rx, day.tx), (0, 0), "首次运行以当前累计为基线");
        assert_eq!(
            (day.baseline.rx_base, day.baseline.tx_base),
            (13_700_000, 21_300_000)
        );
    }

    #[test]
    fn counter_reset_and_interface_change_rebuild_baseline() {
        let base = TrafficBaseline {
            date: 10,
            iface: "en0".to_string(),
            rx_base: 9_000,
            tx_base: 9_000,
        };
        // 重启后累计归零
        let reset = resolve_day_traffic(Some(&base), counters(10, 20), 10, "en0");
        assert!(reset.baseline_changed);
        assert_eq!((reset.rx, reset.tx), (0, 0));
        // 接口集合变化（换网卡 / VPN 上下线）
        let moved = resolve_day_traffic(Some(&base), counters(9_500, 9_500), 10, "en0,en1");
        assert!(moved.baseline_changed);
        assert_eq!(moved.baseline.iface, "en0,en1");
        assert_eq!((moved.rx, moved.tx), (0, 0));
    }

    fn temp_path(tag: &str) -> std::path::PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir()
            .join(format!("yilan-traffic-{tag}-{nanos}"))
            .join("traffic.json")
    }

    #[test]
    fn baseline_persists_and_survives_reload() {
        let path = temp_path("round-trip");
        let base = TrafficBaseline {
            date: 10,
            iface: "en0".to_string(),
            rx_base: 13_700_000,
            tx_base: 21_300_000,
        };
        base.save(&path).unwrap();
        assert_eq!(TrafficBaseline::load(&path), Some(base));
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn broken_or_missing_baseline_file_is_ignored() {
        let missing = temp_path("missing");
        assert_eq!(TrafficBaseline::load(&missing), None);

        let broken = temp_path("broken");
        fs::create_dir_all(broken.parent().unwrap()).unwrap();
        fs::write(&broken, "{ not json").unwrap();
        assert_eq!(TrafficBaseline::load(&broken), None);
        // 损坏文件按首次运行处理，不 panic
        let day = resolve_day_traffic(None, counters(1_000, 2_000), 10, "en0");
        assert_eq!((day.rx, day.tx), (0, 0));
        let _ = fs::remove_dir_all(broken.parent().unwrap());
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
        let prev: Vec<ProcessCounters> = (1..=12)
            .map(|pid| {
                let name = format!("p{pid}");
                count(pid, &name, 0, 0)
            })
            .collect();
        let now: Vec<ProcessCounters> = (1..=12)
            .map(|pid| {
                let name = format!("p{pid}");
                count(pid, &name, pid as u64 * 1_000, 0)
            })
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
    fn top_processes_merge_same_name() {
        let prev = vec![
            count(1, "Electron", 0, 0),
            count(2, "Electron", 0, 0),
            count(3, "Safari", 0, 0),
        ];
        let now = vec![
            count(1, "Electron", 1_000, 0),
            count(2, "Electron", 2_000, 0),
            count(3, "Safari", 500, 0),
        ];
        let top = top_process_rates(&prev, &now, 1_000);
        assert_eq!(top.len(), 2, "同名进程合并成一行");
        assert_eq!(top[0].name, "Electron");
        assert_eq!(top[0].rx, 3_000);
        assert_eq!(top[1].rx, 500);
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
