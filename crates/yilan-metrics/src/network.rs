//! 网络采样：接口累计字节 → 速率 / 当日累计 / 进程 Top N / Wi-Fi 缓存。
//!
//! 采样口径：`sysinfo::Networks` 给的是接口累计字节（单调递增，跨采样不重置），
//! 差分全部交给 `yilan_core::network` 的纯函数，本层只负责「读数 → 调用纯函数 → 组装」。
//!
//! 边界行为：
//! - 没有任何接口（容器 / 权限受限）：沿用上次基线，速率给 0，不 panic。
//! - 机器睡眠跨零点：唤醒后第一次采样的增量记到当天（不做跨天拆分）。
//! - Wi-Fi 由外部慢探测线程写入缓存，这里只读，不阻塞 1s 节拍。

use std::sync::{Arc, Mutex};

use sysinfo::Networks;
use yilan_core::network::{
    delta_between, local_day_index, rate_between, top_process_rates, ByteCounters, DayTotals,
    ProcessCounters,
};
use yilan_core::{NetworkSnapshot, WifiLink};

/// 网络采样器：持有上一次读数作为差分基线。
pub struct NetworkSampler {
    networks: Option<Networks>,
    previous: Option<ByteCounters>,
    previous_at_ms: u64,
    day: DayTotals,
    previous_processes: Vec<ProcessCounters>,
    wifi: Arc<Mutex<Option<WifiLink>>>,
}

impl NetworkSampler {
    /// Wi-Fi 由独立的慢探测线程写入，这里只读缓存，避免阻塞 1s 节拍。
    pub fn new(wifi: Arc<Mutex<Option<WifiLink>>>) -> Self {
        Self {
            networks: Networks::new_with_refreshed_list().ok(),
            previous: None,
            previous_at_ms: 0,
            day: DayTotals::new(),
            previous_processes: Vec::new(),
            wifi,
        }
    }

    /// 共享的 Wi-Fi 缓存槽，供探测线程与采样线程共用。
    pub fn wifi_cache() -> Arc<Mutex<Option<WifiLink>>> {
        Arc::new(Mutex::new(None))
    }

    pub fn sample(&mut self, now_ms: u64) -> NetworkSnapshot {
        let counters = self.read_counters();
        let (rx_rate, tx_rate, rx_delta, tx_delta, dt_ms) = match (self.previous, counters) {
            (Some(prev), Some(now)) => {
                let dt_ms = now_ms.saturating_sub(self.previous_at_ms);
                let (rx, tx) = rate_between(prev, now, dt_ms);
                let delta = delta_between(prev, now);
                (rx, tx, delta.rx, delta.tx, dt_ms)
            }
            // 首次采样没有基线：速率给 0，累计从本周期开始记。
            _ => (0.0, 0.0, 0, 0, 0),
        };
        if let Some(now) = counters {
            self.previous = Some(now);
            self.previous_at_ms = now_ms;
        }

        let day_index = local_day_index(
            (now_ms / 1000) as i64,
            yilan_platform::clock::utc_offset_secs(),
        );
        let (today_rx, today_tx) = self.day.observe(day_index, rx_delta, tx_delta);

        let processes = yilan_platform::process_net::sample();
        let top_processes = top_process_rates(&self.previous_processes, &processes, dt_ms);
        self.previous_processes = processes;

        NetworkSnapshot {
            rx_rate,
            tx_rate,
            today_rx,
            today_tx,
            top_processes,
            wifi: self.wifi.lock().ok().and_then(|slot| slot.clone()),
        }
    }

    /// 各接口累计字节求和（跳过回环，避免把本机流量算两遍）。
    fn read_counters(&mut self) -> Option<ByteCounters> {
        let networks = self.networks.as_mut()?;
        networks.refresh(true);

        let mut total = ByteCounters::default();
        let mut seen = false;
        for (name, data) in networks.iter() {
            if name.to_string_lossy().starts_with("lo") {
                continue;
            }
            total.rx = total.rx.saturating_add(data.total_received());
            total.tx = total.tx.saturating_add(data.total_transmitted());
            seen = true;
        }
        // 没有任何接口（容器 / 权限受限）时视为拿不到，沿用上一次基线。
        seen.then_some(total)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_are_finite_and_cumulative_totals_never_shrink() {
        let mut sampler = NetworkSampler::new(NetworkSampler::wifi_cache());
        let first = sampler.sample(1_000);
        assert_eq!((first.rx_rate, first.tx_rate), (0.0, 0.0));
        assert_eq!(first.today_rx, 0);
        assert!(first.top_processes.is_empty(), "拿不到进程流量时为空表");

        let second = sampler.sample(2_000);
        assert!(second.rx_rate.is_finite() && second.rx_rate >= 0.0);
        assert!(second.tx_rate.is_finite() && second.tx_rate >= 0.0);
        assert!(second.today_rx >= first.today_rx);
        assert!(second.today_tx >= first.today_tx);
    }

    #[test]
    fn zero_interval_yields_zero_rate_without_panic() {
        let mut sampler = NetworkSampler::new(NetworkSampler::wifi_cache());
        sampler.sample(5_000);
        let again = sampler.sample(5_000);
        assert_eq!((again.rx_rate, again.tx_rate), (0.0, 0.0));
    }

    #[test]
    fn wifi_cache_is_published_into_snapshot() {
        let cache = NetworkSampler::wifi_cache();
        if let Ok(mut slot) = cache.lock() {
            *slot = Some(WifiLink {
                ssid: "HomeNet".to_string(),
                rssi: -52,
                channel: 36,
                tx_rate_mbps: 866.0,
            });
        }
        let mut sampler = NetworkSampler::new(cache);
        let snap = sampler.sample(1_000);
        assert_eq!(snap.wifi.map(|w| w.ssid), Some("HomeNet".to_string()));
    }
}
