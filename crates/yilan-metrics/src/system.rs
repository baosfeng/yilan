//! 系统页指标装配：把平台读数变成快照字段，含节流、首帧丢弃与降级。
//!
//! 单次采样只碰「快」的数据源（GPU / 磁盘 / 内存 / 负载，合计 < 5ms）；
//! 温度走独立线程（IOHID 单次约 20ms），5s 刷新一次缓存，1s 节拍只读缓存。

use std::sync::{Arc, Mutex};
use std::time::Duration;

use yilan_core::{
    disk_rates, disk_stats, load_from_raw, thermal_stats, BatteryStats, DiskCounters, DiskStats,
    GpuGate, GpuStats, LoadAverage, MemoryBreakdown, ThermalStats,
};
use yilan_platform::{battery, disk, gpu, memory};

/// 温度缓存：独立线程写，1s 节拍读。
pub type ThermalCache = Arc<Mutex<Option<f32>>>;

/// 温度刷新间隔。
const THERMAL_INTERVAL: Duration = Duration::from_secs(5);
/// 电量刷新间隔（IOPowerSources 不必每秒问）。
const BATTERY_INTERVAL_MS: u64 = 5_000;
/// 容量刷新间隔（挂载变化很慢）。
const CAPACITY_INTERVAL_MS: u64 = 10_000;

/// 一次采样产出的系统页字段。
#[derive(Debug, Clone, Default)]
pub struct SystemParts {
    pub gpu: Option<GpuStats>,
    pub disk: Option<DiskStats>,
    pub thermal: Option<ThermalStats>,
    pub battery: Option<BatteryStats>,
    pub memory: MemoryBreakdown,
    /// 平台给不出负载时为 None（由上层用 sysinfo 兜底）
    pub load: Option<LoadAverage>,
}

/// 系统页采样器：持有差分基线与节流状态。
pub struct SystemSampler {
    gpu_gate: GpuGate,
    prev_disk: Option<Vec<DiskCounters>>,
    prev_disk_ms: u64,
    thermal: ThermalCache,
    battery: Option<BatteryStats>,
    battery_ms: u64,
    capacity: Option<(u64, u64)>,
    capacity_ms: u64,
}

impl SystemSampler {
    pub fn new(thermal: ThermalCache) -> Self {
        Self {
            gpu_gate: GpuGate::default(),
            prev_disk: None,
            prev_disk_ms: 0,
            thermal,
            battery: None,
            battery_ms: 0,
            capacity: None,
            capacity_ms: 0,
        }
    }

    /// 采样一帧；`mem_used` / `mem_total` 用于平台四段不可得时的近似。
    pub fn sample(&mut self, now_ms: u64, mem_used: u64, mem_total: u64) -> SystemParts {
        SystemParts {
            gpu: self.sample_gpu(),
            disk: self.sample_disk(now_ms),
            thermal: self.sample_thermal(),
            battery: self.sample_battery(now_ms),
            memory: self.sample_memory(mem_used, mem_total),
            load: memory::load_average().map(|raw| load_from_raw(Some(raw))),
        }
    }

    /// 首帧（冷读恒 0）整块丢弃；之后原样透传。
    fn sample_gpu(&mut self) -> Option<GpuStats> {
        let raw = gpu::read();
        let usage = self.gpu_gate.observe(raw.as_ref().map(|raw| raw.usage))?;
        let raw = raw?;
        Some(GpuStats {
            usage,
            mem_used: raw.mem_used,
            mem_total: raw.mem_total,
        })
    }

    /// 磁盘速率按 RegistryEntryID 配对；容量 10s 刷新一次。
    fn sample_disk(&mut self, now_ms: u64) -> Option<DiskStats> {
        if self.capacity.is_none()
            || now_ms.saturating_sub(self.capacity_ms) >= CAPACITY_INTERVAL_MS
        {
            self.capacity = disk::volume_usage();
            self.capacity_ms = now_ms;
        }
        let counters = disk::counters();
        let rates = match (&self.prev_disk, &counters) {
            (Some(prev), Some(now)) => {
                disk_rates(prev, now, now_ms.saturating_sub(self.prev_disk_ms))
            }
            _ => Default::default(),
        };
        if let Some(now) = counters {
            self.prev_disk = Some(now);
            self.prev_disk_ms = now_ms;
        }
        let (used, total) = self.capacity.unwrap_or((0, 0));
        (self.prev_disk.is_some() || self.capacity.is_some())
            .then(|| disk_stats(rates, used, total))
    }

    fn sample_thermal(&mut self) -> Option<ThermalStats> {
        let temp = self.thermal.lock().ok().and_then(|slot| *slot);
        thermal_stats(temp, None)
    }

    fn sample_battery(&mut self, now_ms: u64) -> Option<BatteryStats> {
        if self.battery.is_none() || now_ms.saturating_sub(self.battery_ms) >= BATTERY_INTERVAL_MS {
            self.battery = battery::read();
            self.battery_ms = now_ms;
        }
        self.battery
    }

    /// 四段优先用平台页统计；拿不到时用 sysinfo 的 used/total 近似（其余段为 0）。
    fn sample_memory(&mut self, mem_used: u64, mem_total: u64) -> MemoryBreakdown {
        if let Some(read) = memory::read() {
            return read.pages.to_breakdown(read.page_size, memory::pressure());
        }
        MemoryBreakdown {
            app: mem_used.min(mem_total),
            ..MemoryBreakdown::default()
        }
    }
}

/// 温度探针线程：5s 一读写缓存；私有 API 不可用时整块保持 None，60s 后重试。
pub fn spawn_thermal_probe() -> ThermalCache {
    let cache: ThermalCache = Arc::new(Mutex::new(None));
    let slot = Arc::clone(&cache);
    std::thread::spawn(move || loop {
        match yilan_platform::thermal::ThermalProbe::open() {
            Some(probe) => loop {
                let temp = probe.cpu_temp_c();
                if let Ok(mut slot) = slot.lock() {
                    *slot = temp;
                }
                std::thread::sleep(THERMAL_INTERVAL);
            },
            None => std::thread::sleep(Duration::from_secs(60)),
        }
    });
    cache
}
