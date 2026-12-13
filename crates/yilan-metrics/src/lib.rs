//! 系统指标采样：CPU / 内存 / 进程数 / 网络。
//!
//! 采样口径与平台无关，具体读数交给 sysinfo 与 `yilan-platform`；本层只负责把读数变成快照。

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use sysinfo::{CpuRefreshKind, MemoryRefreshKind, ProcessesToUpdate, RefreshKind, System};
use yilan_core::{MetricsSnapshot, WifiLink};

mod network;
pub mod process;

pub use network::NetworkSampler;

use process::TrafficCache;

pub struct Sampler {
    sys: System,
    network: NetworkSampler,
}

impl Sampler {
    /// 只在内存里跑（不落盘、不启探针线程），供测试与嵌入式调用。
    pub fn new() -> Self {
        Self::build(NetworkSampler::wifi_cache(), process::cache(), None)
    }

    /// 应用入口：Wi-Fi 与进程探针由外部线程填入缓存，当日基线落盘到 config 目录。
    pub fn with_caches(wifi: Arc<Mutex<Option<WifiLink>>>, traffic: TrafficCache) -> Self {
        Self::build(wifi, traffic, yilan_platform::paths::traffic_path())
    }

    fn build(
        wifi: Arc<Mutex<Option<WifiLink>>>,
        traffic: TrafficCache,
        baseline_path: Option<PathBuf>,
    ) -> Self {
        let mut sys = System::new_with_specifics(
            RefreshKind::nothing()
                .with_cpu(CpuRefreshKind::everything())
                .with_memory(MemoryRefreshKind::everything()),
        )
        .expect("sysinfo: 初始化系统信息失败");
        // 首次读数没有基线，先采一次，避免第一个快照恒为 0。
        sys.refresh_cpu_usage();
        std::thread::sleep(std::time::Duration::from_millis(120));
        Self {
            sys,
            network: NetworkSampler::with_baseline_path(wifi, traffic, baseline_path),
        }
    }

    pub fn snapshot(&mut self) -> MetricsSnapshot {
        let now_ms = now_ms();
        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();
        self.sys.refresh_processes(ProcessesToUpdate::All, true);

        let cpu_per_core = self.sys.cpus().iter().map(|c| c.usage() / 100.0).collect();

        MetricsSnapshot {
            cpu: self.sys.global_cpu_usage() / 100.0,
            cpu_per_core,
            mem_used: self.sys.used_memory(),
            mem_total: self.sys.total_memory(),
            process_count: self.sys.processes().len(),
            sampled_at_ms: now_ms,
            network: Some(self.network.sample(now_ms)),
        }
    }
}

impl Default for Sampler {
    fn default() -> Self {
        Self::new()
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_has_sane_ranges() {
        let mut sampler = Sampler::new();
        let snap = sampler.snapshot();
        assert!(
            (0.0..=1.0).contains(&snap.cpu),
            "cpu out of range: {}",
            snap.cpu
        );
        assert!(snap.mem_total > 0);
        assert!(snap.mem_used <= snap.mem_total);
        assert!(!snap.cpu_per_core.is_empty());
        let network = snap.network.expect("网络快照应始终存在（拿不到给 0）");
        assert!(network.rx_rate >= 0.0 && network.tx_rate >= 0.0);
    }
}
