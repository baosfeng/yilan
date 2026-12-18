//! 系统指标采样：CPU / 内存 / 进程数 / 网络。
//!
//! 采样口径与平台无关，具体读数交给 sysinfo 与 `yilan-platform`；本层只负责把读数变成快照。

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use sysinfo::{CpuRefreshKind, MemoryRefreshKind, ProcessesToUpdate, RefreshKind, System};
use yilan_core::{top_by_cpu, top_by_mem, LoadAverage, MetricsSnapshot, ProcessLoad, WifiLink};

mod network;
pub mod process;
pub mod proctree;
pub mod system;

pub use network::NetworkSampler;
pub use proctree::{process_detail, process_tree};
pub use system::{
    sensor_cache, spawn_smart_probe, spawn_thermal_probe, SmartCache, SystemParts, SystemSampler,
    ThermalCache,
};

use process::TrafficCache;

pub struct Sampler {
    sys: System,
    network: NetworkSampler,
    system: SystemSampler,
}

impl Sampler {
    /// 只在内存里跑（不落盘、不启探针线程），供测试与嵌入式调用。
    pub fn new() -> Self {
        Self::build(
            NetworkSampler::wifi_cache(),
            process::cache(),
            None,
            system::SystemSampler::new(system::ThermalCache::default()),
        )
    }

    /// 应用入口：Wi-Fi 与进程探针由外部线程填入缓存，当日基线落盘到 config 目录。
    pub fn with_caches(
        wifi: Arc<Mutex<Option<WifiLink>>>,
        traffic: TrafficCache,
        thermal: ThermalCache,
    ) -> Self {
        Self::build(
            wifi,
            traffic,
            yilan_platform::paths::traffic_path(),
            SystemSampler::new(thermal),
        )
    }

    fn build(
        wifi: Arc<Mutex<Option<WifiLink>>>,
        traffic: TrafficCache,
        baseline_path: Option<PathBuf>,
        system: SystemSampler,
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
            system,
        }
    }

    pub fn snapshot(&mut self) -> MetricsSnapshot {
        let now_ms = now_ms();
        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();
        self.sys.refresh_processes(ProcessesToUpdate::All, true);

        let cpu_per_core = self.sys.cpus().iter().map(|c| c.usage() / 100.0).collect();
        let mem_used = self.sys.used_memory();
        let mem_total = self.sys.total_memory();
        let parts = self.system.sample(now_ms, mem_used, mem_total);
        let loads: Vec<ProcessLoad> = self
            .sys
            .processes()
            .values()
            .map(|process| {
                let cpu = process.cpu_usage() / 100.0;
                let mem = process.memory();
                ProcessLoad {
                    pid: process.pid().as_u32(),
                    name: process.name().to_string_lossy().into_owned(),
                    // cpu 0 是合法空闲值；mem 0 说明 sysinfo 读不到，按契约给 None。
                    cpu: cpu.is_finite().then_some(cpu),
                    mem: (mem > 0).then_some(mem),
                }
            })
            .collect();

        MetricsSnapshot {
            cpu: self.sys.global_cpu_usage() / 100.0,
            cpu_per_core,
            mem_used,
            mem_total,
            process_count: self.sys.processes().len(),
            sampled_at_ms: now_ms,
            network: Some(self.network.sample(now_ms)),
            gpu: parts.gpu,
            disk: parts.disk,
            thermal: parts.thermal,
            battery: parts.battery,
            battery_health: parts.battery_health,
            sensors: parts.sensors,
            volumes: parts.volumes,
            memory: parts.memory,
            load: parts.load.unwrap_or_else(sysinfo_load_average),
            top_cpu: top_by_cpu(&loads),
            top_mem: top_by_mem(&loads),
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

/// 平台层给不出负载时的兜底（Windows 只有 sysinfo 这条路）。
fn sysinfo_load_average() -> LoadAverage {
    match System::load_average() {
        Ok(avg) => LoadAverage {
            one: avg.one as f32,
            five: avg.five as f32,
            fifteen: avg.fifteen as f32,
        },
        Err(_) => LoadAverage::default(),
    }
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
        assert!(snap.load.one >= 0.0 && snap.load.fifteen >= 0.0);
        if let Some(disk) = snap.disk {
            assert!(disk.total > 0, "有磁盘时容量应大于 0");
            assert!(disk.used <= disk.total);
            assert!(disk.read_bps >= 0.0 && disk.write_bps >= 0.0);
        }
        if let Some(gpu) = snap.gpu {
            assert!((0.0..=1.0).contains(&gpu.usage), "gpu 越界: {}", gpu.usage);
        }
        // 进程榜：最多 10 条、按各自口径降序、缺值排最后
        assert!(snap.top_cpu.len() <= 10 && snap.top_mem.len() <= 10);
        assert!(!snap.top_cpu.is_empty(), "进程榜应非空");
        assert!(snap
            .top_cpu
            .windows(2)
            .all(|w| w[0].cpu.unwrap_or(f32::MIN) >= w[1].cpu.unwrap_or(f32::MIN)));
        assert!(snap
            .top_mem
            .windows(2)
            .all(|w| w[0].mem.unwrap_or(0) >= w[1].mem.unwrap_or(0)));
    }

    /// macOS：首帧 GPU 冷读恒为 0，必须丢弃；第二帧起才有真读数。
    #[cfg(target_os = "macos")]
    #[test]
    fn gpu_first_frame_is_dropped() {
        let mut sampler = Sampler::new();
        assert!(sampler.snapshot().gpu.is_none(), "首帧应丢弃");
        let second = sampler.snapshot();
        if let Some(gpu) = second.gpu {
            assert!((0.0..=1.0).contains(&gpu.usage));
        }
    }

    /// macOS：四段之和应接近 used（cached 另计，不参与 used 口径）。
    #[cfg(target_os = "macos")]
    #[test]
    fn memory_segments_match_used_memory() {
        let mut sampler = Sampler::new();
        let snap = sampler.snapshot();
        let segmented = snap
            .memory
            .wired
            .saturating_add(snap.memory.compressed)
            .saturating_add(snap.memory.app);
        assert!(segmented > 0, "四段应非零");
        assert!(
            segmented.abs_diff(snap.mem_used) <= snap.mem_used / 4,
            "四段 {segmented} 与 used {} 偏差过大",
            snap.mem_used
        );
    }
}
