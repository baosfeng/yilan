//! 系统页指标装配：把平台读数变成快照字段，含节流、首帧丢弃与降级。
//!
//! 单次采样只碰「快」的数据源（GPU / 磁盘 / 内存 / 负载，合计 < 5ms）；
//! 温度与逐路传感器走独立线程（IOHID 单次约 20ms），5s 刷新一次缓存，1s 节拍只读缓存。

use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use yilan_core::{
    disk_rates, disk_stats, load_from_raw, thermal_stats, BatteryHealth, BatteryStats,
    DiskCounters, DiskSmart, DiskStats, GpuGate, GpuStats, LoadAverage, MemoryBreakdown,
    SensorSnapshot, ThermalStats, VolumeStats,
};
use yilan_platform::{battery, disk, gpu, memory, sensors};

/// 温度缓存：独立线程写，1s 节拍读。
pub type ThermalCache = Arc<Mutex<Option<f32>>>;
/// 逐路传感器缓存：独立线程写，1s 节拍读。
pub type SensorCache = Arc<Mutex<Option<SensorSnapshot>>>;
/// SMART 缓存：独立线程写（60s 刷新），1s 节拍读。
pub type SmartCache = Arc<Mutex<Option<DiskSmart>>>;

/// 温度 / 传感器刷新间隔。
const THERMAL_INTERVAL: Duration = Duration::from_secs(5);
/// 电量与电池健康刷新间隔（IOPowerSources 不必每秒问）。
const BATTERY_INTERVAL_MS: u64 = 5_000;
/// 容量刷新间隔（挂载变化很慢）。
const CAPACITY_INTERVAL_MS: u64 = 10_000;
/// 卷列表刷新间隔（与容量同源，稍慢一拍）。
const VOLUME_INTERVAL_MS: u64 = 10_000;
/// SMART 刷新间隔：`diskutil` 走子进程（最长 2s×2），独立线程 60s 问一次足够。
const SMART_INTERVAL: Duration = Duration::from_secs(60);

/// 一次采样产出的系统页字段。
#[derive(Debug, Clone, Default)]
pub struct SystemParts {
    pub gpu: Option<GpuStats>,
    pub disk: Option<DiskStats>,
    pub thermal: Option<ThermalStats>,
    pub battery: Option<BatteryStats>,
    pub battery_health: Option<BatteryHealth>,
    pub sensors: Option<SensorSnapshot>,
    pub volumes: Vec<VolumeStats>,
    pub memory: MemoryBreakdown,
    /// 平台给不出负载时为 None（由上层用 sysinfo 兜底）
    pub load: Option<LoadAverage>,
}

/// 系统页采样器：持有差分基线与节流状态。
pub struct SystemSampler {
    gpu_gate: GpuGate,
    gpu_probe: gpu::GpuProbe,
    /// 最近一次扩展读数（频率 / 温度 / 功耗），`sample_gpu` 更新、`sample_thermal` 取功耗。
    gpu_ext: gpu::GpuExtended,
    prev_disk: Option<Vec<DiskCounters>>,
    prev_disk_ms: u64,
    thermal: ThermalCache,
    sensors: SensorCache,
    battery: Option<BatteryStats>,
    battery_health: Option<BatteryHealth>,
    battery_ms: u64,
    capacity: Option<(u64, u64)>,
    capacity_ms: u64,
    volumes: Vec<VolumeStats>,
    volumes_ms: u64,
}

impl SystemSampler {
    pub fn new(thermal: ThermalCache) -> Self {
        Self {
            gpu_gate: GpuGate::default(),
            gpu_probe: gpu::GpuProbe::open(),
            gpu_ext: gpu::GpuExtended::default(),
            prev_disk: None,
            prev_disk_ms: 0,
            thermal,
            sensors: sensor_cache(),
            battery: None,
            battery_health: None,
            battery_ms: 0,
            capacity: None,
            capacity_ms: 0,
            volumes: Vec::new(),
            volumes_ms: 0,
        }
    }

    /// 采样一帧；`mem_used` / `mem_total` 用于平台四段不可得时的近似。
    pub fn sample(&mut self, now_ms: u64, mem_used: u64, mem_total: u64) -> SystemParts {
        // 顺序有意义：`sample_gpu` 先刷新 gpu_ext，`sample_thermal` 再取其中的功耗。
        let gpu = self.sample_gpu();
        let disk = self.sample_disk(now_ms);
        let thermal = self.sample_thermal();
        let battery = self.sample_battery(now_ms);
        let battery_health = self.sample_battery_health(now_ms);
        let sensors = self.sample_sensors();
        let volumes = self.sample_volumes(now_ms);
        let memory = self.sample_memory(mem_used, mem_total);
        let load = memory::load_average().map(|raw| load_from_raw(Some(raw)));
        SystemParts {
            gpu,
            disk,
            thermal,
            battery,
            battery_health,
            sensors,
            volumes,
            memory,
            load,
        }
    }

    /// 首帧（冷读恒 0）整块丢弃；之后原样透传。
    /// 扩展探针每帧都读（首帧只建立 IOReport 基线），频率 / 温度并入 GpuStats，功耗留给 thermal。
    fn sample_gpu(&mut self) -> Option<GpuStats> {
        self.gpu_ext = self.gpu_probe.read_extended();
        let raw = gpu::read();
        let usage = self.gpu_gate.observe(raw.as_ref().map(|raw| raw.usage))?;
        let raw = raw?;
        Some(GpuStats {
            usage,
            mem_used: raw.mem_used,
            mem_total: raw.mem_total,
            freq_mhz: self.gpu_ext.freq_mhz,
            temp_c: self.gpu_ext.temp_c,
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
        thermal_stats(temp, self.gpu_ext.power_w)
    }

    /// 逐路传感器只读缓存（5s 一更），1s 节拍不重读 IOHID。
    fn sample_sensors(&self) -> Option<SensorSnapshot> {
        self.sensors.lock().ok().and_then(|slot| slot.clone())
    }

    /// 分区容量 10s 刷新一次。
    fn sample_volumes(&mut self, now_ms: u64) -> Vec<VolumeStats> {
        if self.volumes.is_empty() || now_ms.saturating_sub(self.volumes_ms) >= VOLUME_INTERVAL_MS {
            self.volumes = disk::volumes();
            self.volumes_ms = now_ms;
        }
        self.volumes.clone()
    }

    fn sample_battery(&mut self, now_ms: u64) -> Option<BatteryStats> {
        if self.battery.is_none() || now_ms.saturating_sub(self.battery_ms) >= BATTERY_INTERVAL_MS {
            self.battery = battery::read();
            self.battery_ms = now_ms;
        }
        self.battery
    }

    /// 电池健康与电量同一节拍刷新（同源 IOKit，5s 足够）。
    fn sample_battery_health(&mut self, now_ms: u64) -> Option<BatteryHealth> {
        if self.battery_health.is_none()
            || now_ms.saturating_sub(self.battery_ms) >= BATTERY_INTERVAL_MS
        {
            self.battery_health = battery::read_health();
        }
        self.battery_health
    }

    /// 四段优先用平台页统计；拿不到时用 sysinfo 的 used/total 近似（其余段为 0）。
    fn sample_memory(&mut self, mem_used: u64, mem_total: u64) -> MemoryBreakdown {
        let mut breakdown = if let Some(read) = memory::read() {
            read.pages.to_breakdown(read.page_size, memory::pressure())
        } else {
            MemoryBreakdown {
                app: mem_used.min(mem_total),
                ..MemoryBreakdown::default()
            }
        };
        if let Some(swap) = memory::swap_usage() {
            breakdown.swap_used_bytes = Some(swap.used_bytes);
            breakdown.swap_total_bytes = Some(swap.total_bytes);
        }
        breakdown.pressure_percent = memory::pressure_percent();
        breakdown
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

/// SMART 探针线程：立即采一次、之后每 60s 刷新；1s 节拍只读缓存。
/// 只在用户启用 smartStatus 规则后由桌面采样循环启动（见 state.rs），默认关时不跑 `diskutil`。
pub fn spawn_smart_probe() -> SmartCache {
    let cache: SmartCache = Arc::new(Mutex::new(None));
    let slot = Arc::clone(&cache);
    std::thread::spawn(move || loop {
        let status = disk::smart_status();
        if let Ok(mut slot) = slot.lock() {
            *slot = Some(status);
        }
        std::thread::sleep(SMART_INTERVAL);
    });
    cache
}

/// 逐路传感器线程：进程内只起一个（多处 `SystemSampler::new` 共享同一份缓存）。
pub fn sensor_cache() -> SensorCache {
    static CACHE: OnceLock<SensorCache> = OnceLock::new();
    CACHE
        .get_or_init(|| {
            let cache: SensorCache = Arc::new(Mutex::new(None));
            let slot = Arc::clone(&cache);
            std::thread::spawn(move || loop {
                match sensors::SensorProbe::open() {
                    Some(probe) => loop {
                        let snapshot = probe.read(now_ms());
                        if let Ok(mut slot) = slot.lock() {
                            *slot = Some(snapshot);
                        }
                        std::thread::sleep(THERMAL_INTERVAL);
                    },
                    None => std::thread::sleep(Duration::from_secs(60)),
                }
            });
            cache
        })
        .clone()
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 真机自检：传感器线程跑起来后，缓存里应有温度读数；没有探针的机器允许为空。
    #[test]
    fn sensor_cache_fills_temperatures() {
        let cache = sensor_cache();
        let mut waited = 0;
        while waited < 40 {
            if cache.lock().map(|slot| slot.is_some()).unwrap_or(false) {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
            waited += 1;
        }
        let snapshot = cache.lock().ok().and_then(|slot| slot.clone());
        if let Some(snapshot) = snapshot {
            assert!(!snapshot.sensors.is_empty(), "探针可用时应有逐路读数");
            for sensor in &snapshot.sensors {
                if let Some(value) = sensor.value {
                    let (low, high) = sensor.kind.range();
                    assert!(
                        (low..=high).contains(&value),
                        "{} 越界: {value}",
                        sensor.name
                    );
                }
            }
        }
    }

    /// 验收取证：`YILAN_DUMP_GPU_DISK=1 cargo test -p yilan-metrics --lib dump_gpu_disk_readings -- --nocapture`
    /// 打印第二帧 GPU（频率 / 温度）/ thermal 功耗 / 磁盘忙时 / 本进程磁盘累计，供与
    /// `ioreg` / `Activity Monitor` 对照。
    #[test]
    fn dump_gpu_disk_readings() {
        if std::env::var("YILAN_DUMP_GPU_DISK").is_err() {
            return;
        }
        let mut sampler = SystemSampler::new(spawn_thermal_probe());
        let _ = sampler.sample(now_ms(), 0, 0);
        std::thread::sleep(Duration::from_millis(1_100));
        let parts = sampler.sample(now_ms(), 0, 0);
        println!(
            "GPU {}",
            serde_json::to_string(&parts.gpu).unwrap_or_default()
        );
        println!(
            "DISK {}",
            serde_json::to_string(&parts.disk).unwrap_or_default()
        );
        println!(
            "THERMAL {}",
            serde_json::to_string(&parts.thermal).unwrap_or_default()
        );
        println!(
            "PROC_DISK {:?}",
            yilan_platform::proc::disk_io(std::process::id())
        );
    }

    /// 真机自检：第二帧的扩展字段若存在必须在合理量程内（允许 None）。
    #[test]
    fn gpu_extended_fields_are_plausible_or_absent() {
        let mut sampler = SystemSampler::new(spawn_thermal_probe());
        let _ = sampler.sample(now_ms(), 0, 0);
        std::thread::sleep(Duration::from_millis(1_100));
        let parts = sampler.sample(now_ms(), 0, 0);
        if let Some(gpu) = parts.gpu {
            if let Some(freq) = gpu.freq_mhz {
                assert!((100..=5_000).contains(&freq), "GPU 频率越界: {freq}");
            }
            if let Some(temp) = gpu.temp_c {
                assert!((1.0..=150.0).contains(&temp), "GPU 温度越界: {temp}");
            }
        }
        if let Some(thermal) = parts.thermal {
            if let Some(power) = thermal.gpu_power_w {
                assert!((0.0..=1000.0).contains(&power), "GPU 功耗越界: {power}");
            }
        }
        if let Some(disk) = parts.disk {
            if let Some(busy) = disk.busy_percent {
                assert!((0.0..=100.0).contains(&busy), "磁盘忙时越界: {busy}");
            }
        }
    }

    /// 验收取证：`YILAN_DUMP_SENSORS=1 cargo t -p yilan-metrics -- --nocapture` 打印
    /// 本机真实读数（传感器 / 风扇 / 电池健康 / 分区），供与 `ioreg` / `df -h` 逐项对照。
    #[test]
    fn dump_acceptance_readings() {
        if std::env::var("YILAN_DUMP_SENSORS").is_err() {
            return;
        }
        let mut sampler = SystemSampler::new(spawn_thermal_probe());
        // 等传感器线程填第一帧
        std::thread::sleep(Duration::from_millis(600));
        let parts = sampler.sample(now_ms(), 0, 0);
        println!(
            "SENSORS {}",
            serde_json::to_string(&parts.sensors).unwrap_or_default()
        );
        println!(
            "VOLUMES {}",
            serde_json::to_string(&parts.volumes).unwrap_or_default()
        );
        println!(
            "BATTERY_HEALTH {}",
            serde_json::to_string(&parts.battery_health).unwrap_or_default()
        );
        println!(
            "BATTERY {}",
            serde_json::to_string(&parts.battery).unwrap_or_default()
        );
        println!(
            "SMART {}",
            serde_json::to_string(&yilan_platform::disk::smart_status()).unwrap_or_default()
        );
        if let Some(snapshot) = parts.sensors.as_ref() {
            println!(
                "SENSOR_HISTORY_TARGETS {}",
                serde_json::to_string(&yilan_core::sensor_history_targets(snapshot))
                    .unwrap_or_default()
            );
            println!(
                "SENSOR_HISTORY_READINGS {}",
                serde_json::to_string(&yilan_core::sensor_history_readings(snapshot))
                    .unwrap_or_default()
            );
        }
    }
}
