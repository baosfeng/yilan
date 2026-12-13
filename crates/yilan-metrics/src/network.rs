//! 网络采样：接口累计字节 → 速率 / 当日累计 / 进程 Top N / Wi-Fi 缓存。
//!
//! 采样口径：
//! - 速率：两次采样的累计字节差分；
//! - 当日流量：`当前累计 - 当日基线`，基线持久化在 `config_dir/yilan/traffic.json`；
//! - 进程 Top：由独立探针线程差分后写入缓存，这里只读；
//! - Wi-Fi：由独立慢探测线程写入缓存，这里只读。
//!
//! 边界行为：没有任何接口（容器 / 权限受限）时速率给 0、当日量沿用 0，不 panic；
//! 机器睡眠跨零点时唤醒后的首帧会重建基线（当日量从唤醒时刻重新计）。

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use sysinfo::Networks;
use yilan_core::network::{
    local_day_index, rate_between, resolve_day_traffic, ByteCounters, TrafficBaseline,
};
use yilan_core::{NetworkSnapshot, WifiLink};

use crate::process::TrafficCache;

/// 网络采样器：持有上一次读数与当日基线。
pub struct NetworkSampler {
    networks: Option<Networks>,
    previous: Option<ByteCounters>,
    previous_at_ms: u64,
    baseline: Option<TrafficBaseline>,
    baseline_path: Option<PathBuf>,
    persist_warned: bool,
    wifi: Arc<Mutex<Option<WifiLink>>>,
    traffic: TrafficCache,
}

impl NetworkSampler {
    /// 应用入口：基线落盘到 `config_dir/yilan/traffic.json`。
    pub fn new(wifi: Arc<Mutex<Option<WifiLink>>>, traffic: TrafficCache) -> Self {
        Self::with_baseline_path(wifi, traffic, yilan_platform::paths::traffic_path())
    }

    /// 显式指定基线路径；`None` 表示只在内存里跑（测试 / 无配置目录）。
    pub fn with_baseline_path(
        wifi: Arc<Mutex<Option<WifiLink>>>,
        traffic: TrafficCache,
        baseline_path: Option<PathBuf>,
    ) -> Self {
        let baseline = baseline_path.as_deref().and_then(TrafficBaseline::load);
        Self {
            networks: Networks::new_with_refreshed_list().ok(),
            previous: None,
            previous_at_ms: 0,
            baseline,
            baseline_path,
            persist_warned: false,
            wifi,
            traffic,
        }
    }

    /// 共享的 Wi-Fi 缓存槽，供探测线程与采样线程共用。
    pub fn wifi_cache() -> Arc<Mutex<Option<WifiLink>>> {
        Arc::new(Mutex::new(None))
    }

    pub fn sample(&mut self, now_ms: u64) -> NetworkSnapshot {
        let reading = self.read_counters();

        let (rx_rate, tx_rate) = match (self.previous, reading.as_ref()) {
            (Some(prev), Some((now, _))) => {
                let dt_ms = now_ms.saturating_sub(self.previous_at_ms);
                rate_between(prev, *now, dt_ms)
            }
            // 首次采样没有基线：速率给 0，累计从本帧开始记。
            _ => (0.0, 0.0),
        };
        if let Some((now, _)) = reading.as_ref() {
            self.previous = Some(*now);
            self.previous_at_ms = now_ms;
        }

        let (today_rx, today_tx) = match reading.as_ref() {
            Some((now, iface)) => self.resolve_today(*now, iface, now_ms),
            None => (0, 0),
        };

        NetworkSnapshot {
            rx_rate,
            tx_rate,
            today_rx,
            today_tx,
            top_processes: self
                .traffic
                .lock()
                .map(|slot| slot.clone())
                .unwrap_or_default(),
            wifi: self.wifi.lock().ok().and_then(|slot| slot.clone()),
        }
    }

    /// 当日流量 = 当前累计 - 基线；首次 / 跨天 / 计数器归零 / 接口变化时重建并落盘。
    fn resolve_today(&mut self, now: ByteCounters, iface: &str, now_ms: u64) -> (u64, u64) {
        let day_index = local_day_index(
            (now_ms / 1000) as i64,
            yilan_platform::clock::utc_offset_secs(),
        );
        let resolved = resolve_day_traffic(self.baseline.as_ref(), now, day_index, iface);
        if resolved.baseline_changed {
            self.baseline = Some(resolved.baseline.clone());
            self.persist(&resolved.baseline);
        }
        (resolved.rx, resolved.tx)
    }

    fn persist(&mut self, baseline: &TrafficBaseline) {
        let Some(path) = self.baseline_path.as_deref() else {
            return;
        };
        if let Err(err) = baseline.save(path) {
            // 写失败只提示一次，不影响运行时口径。
            if !self.persist_warned {
                self.persist_warned = true;
                eprintln!("yilan: 保存流量基线失败 {err}");
            }
        }
    }

    /// 各接口累计字节求和（跳过回环），并给出接口签名用于基线校验。
    fn read_counters(&mut self) -> Option<(ByteCounters, String)> {
        let networks = self.networks.as_mut()?;
        networks.refresh(true);

        let mut total = ByteCounters::default();
        let mut names: Vec<String> = Vec::new();
        for (name, data) in networks.iter() {
            let name = name.to_string_lossy();
            if name.starts_with("lo") {
                continue;
            }
            total.rx = total.rx.saturating_add(data.total_received());
            total.tx = total.tx.saturating_add(data.total_transmitted());
            names.push(name.into_owned());
        }
        // 没有任何接口（容器 / 权限受限）视为拿不到，沿用上一次基线。
        if names.is_empty() {
            return None;
        }
        names.sort();
        Some((total, names.join(",")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use yilan_core::ProcessTraffic;

    fn sampler() -> NetworkSampler {
        NetworkSampler::with_baseline_path(
            NetworkSampler::wifi_cache(),
            crate::process::cache(),
            None,
        )
    }

    #[test]
    fn samples_are_finite_and_totals_never_shrink() {
        let mut sampler = sampler();
        let first = sampler.sample(1_000);
        assert_eq!((first.rx_rate, first.tx_rate), (0.0, 0.0));
        assert_eq!(first.today_rx, 0);
        assert!(first.top_processes.is_empty(), "没有探针数据时为空表");

        let second = sampler.sample(2_000);
        assert!(second.rx_rate.is_finite() && second.rx_rate >= 0.0);
        assert!(second.tx_rate.is_finite() && second.tx_rate >= 0.0);
        assert!(second.today_rx >= first.today_rx);
        assert!(second.today_tx >= first.today_tx);
    }

    #[test]
    fn zero_interval_yields_zero_rate_without_panic() {
        let mut sampler = sampler();
        sampler.sample(5_000);
        let again = sampler.sample(5_000);
        assert_eq!((again.rx_rate, again.tx_rate), (0.0, 0.0));
    }

    #[test]
    fn caches_are_published_into_snapshot() {
        let mut sampler = sampler();
        if let Ok(mut slot) = sampler.wifi.lock() {
            *slot = Some(WifiLink {
                ssid: "<redacted>".to_string(),
                rssi: -52,
                channel: 36,
                tx_rate_mbps: 866.0,
            });
        }
        if let Ok(mut slot) = sampler.traffic.lock() {
            *slot = vec![ProcessTraffic {
                pid: 42,
                name: "WeChat".to_string(),
                rx: 1_024,
                tx: 2_048,
            }];
        }
        let snap = sampler.sample(1_000);
        assert_eq!(snap.wifi.map(|w| w.ssid), Some("<redacted>".to_string()));
        assert_eq!(snap.top_processes.len(), 1);
        assert_eq!(snap.top_processes[0].name, "WeChat");
    }

    #[test]
    fn baseline_is_persisted_and_reused_on_restart() {
        let dir = std::env::temp_dir().join(format!(
            "yilan-baseline-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let path = dir.join("traffic.json");

        {
            let mut first = NetworkSampler::with_baseline_path(
                NetworkSampler::wifi_cache(),
                crate::process::cache(),
                Some(path.clone()),
            );
            first.sample(1_000);
        }
        let saved = TrafficBaseline::load(&path).expect("首帧应写出基线");
        assert!(saved.rx_base > 0 || saved.tx_base > 0);

        // 重启：基线可读，当日量从基线继续算（不清零）
        let mut restarted = NetworkSampler::with_baseline_path(
            NetworkSampler::wifi_cache(),
            crate::process::cache(),
            Some(path.clone()),
        );
        assert_eq!(
            restarted.baseline.as_ref(),
            Some(&saved),
            "重启后应复用基线"
        );
        let snap = restarted.sample(2_000);
        assert!(snap.today_rx < saved.rx_base.max(1) || snap.today_rx == 0);
        assert_eq!(Arc::strong_count(&restarted.traffic), 1);
        let _ = std::fs::remove_dir_all(dir);
    }
}
