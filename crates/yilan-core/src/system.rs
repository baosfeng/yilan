//! 系统页指标：GPU / 磁盘 / 温度 / 电量 / 内存四段 / 压力 / 负载。
//!
//! 这里只放「已归一化的值类型」与能从两次读数算出来的纯逻辑：
//! 差分、按 RegistryEntryID 配对、单位换算、压力等级映射、首帧丢弃。
//! 读数从哪来（IOKit / sysctl / sysinfo）由 `yilan-platform` 与 `yilan-metrics` 负责。

use serde::{Deserialize, Serialize};

/// GPU 利用率与显存。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct GpuStats {
    /// 设备利用率 0..=1
    pub usage: f32,
    /// 显存已用字节；驱动不提供时为 None
    pub mem_used: Option<u64>,
    /// 显存可用字节；驱动不提供时为 None
    pub mem_total: Option<u64>,
    /// 当前平均频率（MHz）：IOReport 性能状态驻留 × DVFS 频率表；不可得为 None
    #[serde(default)]
    pub freq_mhz: Option<u32>,
    /// GPU 温度（摄氏度）：SMC `Tg*` 传感器平均；不可得为 None
    #[serde(default)]
    pub temp_c: Option<f32>,
}

/// 磁盘读写速率与容量。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct DiskStats {
    pub read_bps: f64,
    pub write_bps: f64,
    /// 每秒 IO 次数；计数器不可得时为 None
    pub iops: Option<f64>,
    /// 已用字节
    pub used: u64,
    /// 总容量字节
    pub total: u64,
    /// 忙时百分比 0..=100；IOKit `Total Time` 计时不可得为 None
    #[serde(default)]
    pub busy_percent: Option<f32>,
}

/// 温度与功耗。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct ThermalStats {
    /// SoC 温度（摄氏度）；拿不到为 None
    pub cpu_temp_c: Option<f32>,
    /// GPU 功耗（瓦）；拿不到为 None
    pub gpu_power_w: Option<f32>,
}

/// 电量。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct BatteryStats {
    /// 0..=100
    pub percent: u8,
    pub charging: bool,
    /// 是否接着外接电源
    pub on_ac: bool,
    /// 充电剩余时间（分钟）；仅充电时有效，不可得 / 不适用为 None（不显示 0 分钟）
    #[serde(default)]
    pub time_to_full_min: Option<u32>,
    /// 充放电状态（core 归一化；旧 payload 缺省按放电）
    #[serde(default)]
    pub state: BatteryState,
}

/// 电池充放电状态（归一化三态）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum BatteryState {
    Charging,
    #[default]
    Discharging,
    Full,
}

/// 充放电状态判定：正在充电优先；否则外接电源且「已充满或 100%」为满电；其余按放电。
/// `charged` 来自 IOPS `Is Charged`；缺键时由 `percent >= 100` 兜底（兼容旧数据）。
pub fn battery_state(charging: bool, on_ac: bool, percent: u8, charged: bool) -> BatteryState {
    if charging {
        BatteryState::Charging
    } else if on_ac && (charged || percent >= 100) {
        BatteryState::Full
    } else {
        BatteryState::Discharging
    }
}

/// 电池健康与电气读数（AppleSmartBattery）；台式机整块 None。
///
/// 健康度 = 当前最大容量 / 设计容量 × 100，见 [`battery_health_percent`]。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct BatteryHealth {
    /// 设计容量（mAh）
    pub design_capacity_mah: Option<u32>,
    /// 当前最大容量（mAh）
    pub max_capacity_mah: Option<u32>,
    /// 循环次数
    pub cycle_count: Option<u32>,
    /// 健康度 %（一位小数）
    pub health_percent: Option<f32>,
    /// 电池电压（mV）
    pub voltage_mv: Option<u32>,
    /// 电池电流（mA，负为放电）
    pub amperage_ma: Option<i32>,
    /// 电池功耗（W）
    pub power_w: Option<f32>,
    /// 放电剩余时间（分钟）
    pub time_remaining_min: Option<u32>,
}

/// 一个挂载卷的容量（分区级，替代「全挂载聚合」口径）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct VolumeStats {
    /// 卷名；拿不到时用挂载点
    pub name: String,
    /// 挂载点，如 `/`、`/System/Volumes/Data`
    pub mount_point: String,
    /// 文件系统类型，如 `apfs`
    pub fs_type: String,
    /// 已用字节
    pub used: u64,
    /// 总容量字节
    pub total: u64,
}

/// 内存压力等级。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum PressureLevel {
    #[default]
    Normal,
    Warning,
    Critical,
}

/// 内存四段（字节）。四段之和即当前被占用的物理内存。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct MemoryBreakdown {
    /// 内核占用，不可换出
    pub wired: u64,
    /// 压缩器里的页
    pub compressed: u64,
    /// 应用内存（internal - purgeable）
    pub app: u64,
    /// 文件缓存（external）
    pub cached: u64,
    pub pressure: PressureLevel,
    /// `vm.swapusage` 的 `xsu_used`（字节）；读不到 / 无 swap 为 None（不伪造 0）
    #[serde(default)]
    pub swap_used_bytes: Option<u64>,
    /// `vm.swapusage` 的 `xsu_total`（字节）；与 swap_used_bytes 成对出现
    #[serde(default)]
    pub swap_total_bytes: Option<u64>,
    /// 内存压力百分比 0..=100（Activity Monitor 同源：100 - kern.memorystatus_level）
    #[serde(default)]
    pub pressure_percent: Option<f32>,
}

/// `vm.swapusage` 的归一化结果（字节）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct SwapUsage {
    pub used_bytes: u64,
    pub total_bytes: u64,
}

/// 把 sysctl `vm.swapusage` 的 total / used 字节归一成展示口径：
/// total 为 0（未启用交换空间）→ None（UI 显示「—」，不伪造 0/0）；
/// used 超出 total 时夹紧，其余原样返回（字节不做换算）。
pub fn swap_usage(total_bytes: u64, used_bytes: u64) -> Option<SwapUsage> {
    if total_bytes == 0 {
        return None;
    }
    Some(SwapUsage {
        used_bytes: used_bytes.min(total_bytes),
        total_bytes,
    })
}

impl MemoryBreakdown {
    /// 四段之和。
    pub fn total(&self) -> u64 {
        self.wired
            .saturating_add(self.compressed)
            .saturating_add(self.app)
            .saturating_add(self.cached)
    }
}

/// 系统负载（1 / 5 / 15 分钟）。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct LoadAverage {
    pub one: f32,
    pub five: f32,
    pub fifteen: f32,
}

/// 单块磁盘（按 RegistryEntryID 标识）的累计计数器。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DiskCounters {
    /// IOKit RegistryEntryID：设备插拔后变化，是唯一可靠的配对键
    pub entry_id: u64,
    pub read_bytes: u64,
    pub write_bytes: u64,
    pub read_ops: u64,
    pub write_ops: u64,
    /// `Total Time (Read) + Total Time (Write)` 累计纳秒；设备不提供为 None
    pub busy_ns: Option<u64>,
}

/// 两次磁盘读数之间的速率。
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DiskRates {
    pub read_bps: f64,
    pub write_bps: f64,
    pub iops: Option<f64>,
    /// 忙时百分比 0..=100；所有设备都没有计时期为 None
    pub busy_percent: Option<f32>,
}

/// 按 RegistryEntryID 配对两次读数，算总读写速率。
///
/// 只有上一帧出现过的 entry_id 才算差分（新设备没有基线）；
/// 计数器变小视为重置（设备重启 / 驱动重载），该块按 0 处理；
/// 所有块都没有 IOPS 计数器时 `iops` 为 None（不是假 0）。
pub fn disk_rates(prev: &[DiskCounters], now: &[DiskCounters], dt_ms: u64) -> DiskRates {
    if dt_ms == 0 {
        return DiskRates::default();
    }
    let dt = dt_ms as f64 / 1000.0;
    let mut read_bytes = 0u64;
    let mut write_bytes = 0u64;
    let mut ops = 0u64;
    let mut has_ops = false;
    let mut busy_ns = 0u64;
    let mut has_busy = false;
    for cur in now {
        let Some(before) = prev.iter().find(|p| p.entry_id == cur.entry_id) else {
            continue;
        };
        read_bytes = read_bytes.saturating_add(cur.read_bytes.saturating_sub(before.read_bytes));
        write_bytes =
            write_bytes.saturating_add(cur.write_bytes.saturating_sub(before.write_bytes));
        if cur.read_ops > 0 || cur.write_ops > 0 {
            has_ops = true;
            ops = ops
                .saturating_add(cur.read_ops.saturating_sub(before.read_ops))
                .saturating_add(cur.write_ops.saturating_sub(before.write_ops));
        }
        if let (Some(cur_busy), Some(prev_busy)) = (cur.busy_ns, before.busy_ns) {
            has_busy = true;
            busy_ns = busy_ns.saturating_add(cur_busy.saturating_sub(prev_busy));
        }
    }
    DiskRates {
        read_bps: read_bytes as f64 / dt,
        write_bps: write_bytes as f64 / dt,
        iops: has_ops.then_some(ops as f64 / dt),
        busy_percent: has_busy.then(|| {
            let ratio = busy_ns as f64 / (dt_ms as f64 * 1_000_000.0) * 100.0;
            ratio.clamp(0.0, 100.0) as f32
        }),
    }
}

/// 速率 + 容量 → 快照字段。
pub fn disk_stats(rates: DiskRates, used: u64, total: u64) -> DiskStats {
    DiskStats {
        read_bps: rates.read_bps,
        write_bps: rates.write_bps,
        iops: rates.iops,
        used,
        total,
        busy_percent: rates.busy_percent,
    }
}

/// 页数 → 字节；页大小由平台运行时给出（本机 16384，禁止写死 4096）。
pub fn pages_to_bytes(pages: u64, page_size: u64) -> u64 {
    pages.saturating_mul(page_size)
}

/// 内存分段的原始页数（平台口径，未换算）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MemoryPages {
    pub wired: u64,
    pub compressed: u64,
    pub app: u64,
    pub cached: u64,
}

impl MemoryPages {
    /// 页数 × 页大小 → 四段字节值。
    pub fn to_breakdown(&self, page_size: u64, pressure: PressureLevel) -> MemoryBreakdown {
        MemoryBreakdown {
            wired: pages_to_bytes(self.wired, page_size),
            compressed: pages_to_bytes(self.compressed, page_size),
            app: pages_to_bytes(self.app, page_size),
            cached: pages_to_bytes(self.cached, page_size),
            pressure,
            ..MemoryBreakdown::default()
        }
    }
}

/// `kern.memorystatus_vm_pressure_level`：1 normal / 2 warning / 4 critical。
/// 其他值（含取不到时的 0）按 normal 处理，不 panic。
pub fn pressure_from_level(level: i32) -> PressureLevel {
    match level {
        2 => PressureLevel::Warning,
        4 => PressureLevel::Critical,
        _ => PressureLevel::Normal,
    }
}

/// `kern.memorystatus_level`（0..=100）→ 压力百分比 `100 - level`（与 Activity Monitor 同源，
/// 口径同 Stats `Modules/RAM/readers.swift` 与 macmon `memory_pressure_percent`）。
/// 越界 / 负值 / 读不到返回 None，不夹紧、不伪造。
pub fn pressure_percent_from_level(level: i32) -> Option<f32> {
    (0..=100).contains(&level).then_some((100 - level) as f32)
}

/// GPU 性能状态驻留 → 平均频率（MHz）。
///
/// `states` 是 `(状态名, 驻留计数)`（IOReport `GPUPH` 的 OFF / P1..P15）；`freqs_mhz` 与活动状态
/// 依次对应（不含 OFF）。`OFF / IDLE / DOWN` 不计入；只取前 `freqs_mhz.len()` 个活动状态。
/// 无活动驻留、频率表为空或状态全丢失 → None（不伪造 0）。
pub fn gpu_freq_mhz(states: &[(String, i64)], freqs_mhz: &[u32]) -> Option<u32> {
    if freqs_mhz.is_empty() {
        return None;
    }
    let start = states
        .iter()
        .position(|(name, _)| !matches!(name.as_str(), "OFF" | "IDLE" | "DOWN"))?;
    let active = states.get(start..start + freqs_mhz.len())?;
    let mut total = 0i64;
    let mut weighted = 0f64;
    for ((_, residency), freq) in active.iter().zip(freqs_mhz) {
        let residency = (*residency).max(0);
        total = total.saturating_add(residency);
        weighted += residency as f64 * *freq as f64;
    }
    if total <= 0 {
        return None;
    }
    Some((weighted / total as f64).round() as u32)
}

/// GPU 温度（SMC `Tg*` 键的读数）→ 平均值；只收 `1..=150` 的有限值，空 → None。
pub fn gpu_temp_average(values: &[f32]) -> Option<f32> {
    let mut sum = 0f64;
    let mut count = 0u32;
    for value in values {
        if value.is_finite() && (1.0..=150.0).contains(value) {
            sum += *value as f64;
            count += 1;
        }
    }
    (count > 0).then_some((sum / count as f64) as f32)
}

/// IOReport 能量计数的原生单位 → 焦耳；只认 `mJ` / `uJ` / `nJ`。
pub fn energy_to_joules(value: f64, unit: &str) -> Option<f64> {
    if !value.is_finite() {
        return None;
    }
    let scale = match unit {
        "mJ" => 1e-3,
        "uJ" => 1e-6,
        "nJ" => 1e-9,
        _ => return None,
    };
    Some(value * scale)
}

/// 能量增量（焦耳）与采样间隔（毫秒）→ 功率（W）；只接受 `0..=1000`。
pub fn power_w_from_energy(joules: f64, dt_ms: u64) -> Option<f32> {
    if dt_ms == 0 || !joules.is_finite() {
        return None;
    }
    let watts = joules / (dt_ms as f64 / 1000.0);
    (watts.is_finite() && (0.0..=1000.0).contains(&watts)).then_some(watts as f32)
}

/// 两次进程 GPU 累计时间（纳秒）与采样窗口（毫秒）→ 窗口内 GPU 时间占比 0..=1。
///
/// 计数器回退按 0；多命令队列并行可能超过墙钟，夹紧到 1；`dt_ms == 0` → None。
pub fn process_gpu_ratio(prev_ns: u64, now_ns: u64, dt_ms: u64) -> Option<f32> {
    if dt_ms == 0 {
        return None;
    }
    let delta = now_ns.saturating_sub(prev_ns) as f64;
    let ratio = delta / (dt_ms as f64 * 1_000_000.0);
    Some(ratio.clamp(0.0, 1.0) as f32)
}

/// GPU 首帧闸门：冷读恒为 0，第一帧直接丢弃。
#[derive(Debug, Default, Clone, Copy)]
pub struct GpuGate {
    primed: bool,
}

impl GpuGate {
    /// 首帧返回 None；之后原样透传（`None` 表示本帧没读到）。
    pub fn observe(&mut self, usage: Option<f32>) -> Option<f32> {
        if !self.primed {
            self.primed = true;
            return None;
        }
        usage
    }
}

/// 电量原始值 → 电量；没有电池（`max` 缺失或为 0）返回 None。
pub fn battery_from_capacity(
    current: Option<i64>,
    max: Option<i64>,
    charging: bool,
    on_ac: bool,
) -> Option<BatteryStats> {
    let max = max.filter(|m| *m > 0)?;
    let current = current?;
    let percent = (current.max(0) as f64 * 100.0 / max as f64).round() as i64;
    let percent = percent.clamp(0, 100) as u8;
    Some(BatteryStats {
        percent,
        charging,
        on_ac,
        time_to_full_min: None,
        state: battery_state(charging, on_ac, percent, false),
    })
}

/// IOPS 字典的原始值 → BatteryStats：容量换算之外补上充电 ETA 与三态。
/// `charged` 为 IOPS `Is Charged`；`time_to_full_raw` 为 `Time to Full Charge`（分钟，-1/0/过大 → None）。
pub fn battery_from_iops(
    current: Option<i64>,
    max: Option<i64>,
    charging: bool,
    on_ac: bool,
    charged: bool,
    time_to_full_raw: Option<i64>,
) -> Option<BatteryStats> {
    let mut stats = battery_from_capacity(current, max, charging, on_ac)?;
    stats.time_to_full_min = crate::system_sensors::time_to_full_min(time_to_full_raw, charging);
    stats.state = battery_state(charging, on_ac, stats.percent, charged);
    Some(stats)
}

/// 温度 / 功耗原始值 → 快照字段，越界值丢弃；两项都拿不到返回 None（整块显示「—」）。
pub fn thermal_stats(cpu_temp_c: Option<f32>, gpu_power_w: Option<f32>) -> Option<ThermalStats> {
    let cpu = cpu_temp_c.filter(|v| (5.0..=150.0).contains(v));
    let power = gpu_power_w.filter(|v| (0.0..=1000.0).contains(v));
    if cpu.is_none() && power.is_none() {
        return None;
    }
    Some(ThermalStats {
        cpu_temp_c: cpu,
        gpu_power_w: power,
    })
}

/// `getloadavg` 三值 → 负载；拿不到给全 0。
pub fn load_from_raw(raw: Option<[f64; 3]>) -> LoadAverage {
    match raw {
        Some([one, five, fifteen]) => LoadAverage {
            one: one as f32,
            five: five as f32,
            fifteen: fifteen as f32,
        },
        None => LoadAverage::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counters(
        entry_id: u64,
        read: u64,
        write: u64,
        read_ops: u64,
        write_ops: u64,
    ) -> DiskCounters {
        DiskCounters {
            entry_id,
            read_bytes: read,
            write_bytes: write,
            read_ops,
            write_ops,
            busy_ns: None,
        }
    }

    fn counters_busy(entry_id: u64, busy_ns: u64) -> DiskCounters {
        DiskCounters {
            entry_id,
            busy_ns: Some(busy_ns),
            ..DiskCounters::default()
        }
    }

    #[test]
    fn disk_rates_pair_by_entry_id_regardless_of_order() {
        let prev = [
            counters(7, 1_000, 2_000, 10, 20),
            counters(3, 10_000, 20_000, 100, 200),
        ];
        // 第二帧顺序颠倒：仍按 entry_id 配对，不按数组下标
        let now = [
            counters(3, 12_000, 21_000, 110, 205),
            counters(7, 5_000, 2_500, 13, 21),
        ];
        let rates = disk_rates(&prev, &now, 1_000);
        assert!((rates.read_bps - 6_000.0).abs() < 0.01);
        assert!((rates.write_bps - 1_500.0).abs() < 0.01);
        let iops = rates.iops.expect("有操作计数时应给出 IOPS");
        assert!((iops - 19.0).abs() < 0.01);
    }

    #[test]
    fn disk_rates_skip_new_devices_and_counter_reset() {
        let prev = [counters(1, 1_000, 1_000, 10, 10)];
        let now = [
            counters(1, 500, 500, 5, 5),
            counters(2, 9_000, 9_000, 90, 90),
        ];
        let rates = disk_rates(&prev, &now, 1_000);
        assert_eq!(rates.read_bps, 0.0, "计数器回绕按 0 处理");
        assert_eq!(rates.write_bps, 0.0);
        assert_eq!(rates.iops, Some(0.0));
        // 零间隔不出速率，也不 panic
        assert_eq!(disk_rates(&prev, &now, 0), DiskRates::default());
    }

    #[test]
    fn disk_rates_without_ops_counters_report_none_iops() {
        let prev = [counters(1, 0, 0, 0, 0)];
        let now = [counters(1, 4_096, 8_192, 0, 0)];
        let rates = disk_rates(&prev, &now, 1_000);
        assert!((rates.read_bps - 4_096.0).abs() < 0.01);
        assert_eq!(rates.iops, None, "没有 IOPS 计数器时给 None 而不是假 0");
    }

    #[test]
    fn memory_breakdown_sums_segments_in_bytes() {
        let pages = MemoryPages {
            wired: 100,
            compressed: 20,
            app: 200,
            cached: 80,
        };
        let breakdown = pages.to_breakdown(16_384, PressureLevel::Warning);
        assert_eq!(breakdown.wired, 1_638_400);
        assert_eq!(breakdown.app, 3_276_800);
        assert_eq!(breakdown.total(), (100 + 20 + 200 + 80) * 16_384);
        assert_eq!(breakdown.pressure, PressureLevel::Warning);
        assert_eq!(pages_to_bytes(0, 16_384), 0);
        // 页大小为 0 时不出字节数，也不 panic
        assert_eq!(pages.to_breakdown(0, PressureLevel::Normal).total(), 0);
    }

    #[test]
    fn pressure_levels_map_from_sysctl() {
        assert_eq!(pressure_from_level(1), PressureLevel::Normal);
        assert_eq!(pressure_from_level(2), PressureLevel::Warning);
        assert_eq!(pressure_from_level(4), PressureLevel::Critical);
        assert_eq!(pressure_from_level(0), PressureLevel::Normal);
        assert_eq!(pressure_from_level(-1), PressureLevel::Normal);
    }

    #[test]
    fn pressure_percent_is_100_minus_level_only_inside_range() {
        assert_eq!(pressure_percent_from_level(0), Some(100.0));
        assert_eq!(pressure_percent_from_level(62), Some(38.0));
        assert_eq!(pressure_percent_from_level(100), Some(0.0));
        assert_eq!(pressure_percent_from_level(-1), None);
        assert_eq!(pressure_percent_from_level(101), None);
    }

    #[test]
    fn swap_usage_normalizes_zero_total_and_clamps_used() {
        assert_eq!(swap_usage(0, 0), None, "无 swap 不伪造 0/0");
        assert_eq!(swap_usage(0, 123), None);
        assert_eq!(
            swap_usage(2_147_483_648, 1_607_204_864),
            Some(SwapUsage {
                used_bytes: 1_607_204_864,
                total_bytes: 2_147_483_648,
            })
        );
        assert_eq!(
            swap_usage(100, 250),
            Some(SwapUsage {
                used_bytes: 100,
                total_bytes: 100,
            })
        );
    }

    #[test]
    fn memory_breakdown_new_fields_are_serde_default_and_round_trip() {
        let old: MemoryBreakdown = serde_json::from_str(
            r#"{"wired":1,"compressed":2,"app":3,"cached":4,"pressure":"warning"}"#,
        )
        .unwrap();
        assert_eq!(old.swap_used_bytes, None);
        assert_eq!(old.swap_total_bytes, None);
        assert_eq!(old.pressure_percent, None);
        assert_eq!(old.pressure, PressureLevel::Warning);

        let new = MemoryBreakdown {
            swap_used_bytes: Some(10),
            swap_total_bytes: Some(20),
            pressure_percent: Some(38.0),
            ..old
        };
        let json = serde_json::to_value(new).unwrap();
        assert_eq!(json["swap_used_bytes"], 10);
        assert_eq!(json["swap_total_bytes"], 20);
        assert_eq!(json["pressure_percent"], 38.0);
        let back: MemoryBreakdown = serde_json::from_value(json).unwrap();
        assert_eq!(back, new);
        let none = MemoryBreakdown::default();
        let json = serde_json::to_value(none).unwrap();
        assert!(json["swap_used_bytes"].is_null());
        assert!(json["pressure_percent"].is_null());
    }

    #[test]
    fn gpu_gate_drops_first_frame() {
        let mut gate = GpuGate::default();
        assert_eq!(gate.observe(Some(0.0)), None, "冷读首帧丢弃");
        assert_eq!(gate.observe(Some(0.42)), Some(0.42));
        assert_eq!(gate.observe(Some(0.0)), Some(0.0), "之后 0 是真读数");
        // 首帧就没读到时同样进入就绪态
        let mut missing = GpuGate::default();
        assert_eq!(missing.observe(None), None);
        assert_eq!(missing.observe(Some(0.1)), Some(0.1));
    }

    #[test]
    fn battery_percent_from_capacity() {
        let stats = battery_from_capacity(Some(85), Some(100), true, true).expect("有电池");
        assert_eq!(stats.percent, 85);
        assert!(stats.charging && stats.on_ac);
        // 容量按百分比口径，也兼容毫安时口径
        assert_eq!(
            battery_from_capacity(Some(4_300), Some(5_000), false, false)
                .unwrap()
                .percent,
            86
        );
        // 越界与缺失都收敛到 0..=100 / None
        assert_eq!(
            battery_from_capacity(Some(120), Some(100), false, false)
                .unwrap()
                .percent,
            100
        );
        assert_eq!(battery_from_capacity(Some(50), Some(0), false, true), None);
        assert_eq!(battery_from_capacity(None, Some(100), false, true), None);
    }

    #[test]
    fn battery_state_prefers_charging_then_full_then_discharging() {
        assert_eq!(battery_state(true, true, 100, true), BatteryState::Charging);
        assert_eq!(
            battery_state(true, false, 50, false),
            BatteryState::Charging
        );
        assert_eq!(battery_state(false, true, 100, true), BatteryState::Full);
        assert_eq!(battery_state(false, true, 100, false), BatteryState::Full);
        assert_eq!(battery_state(false, true, 80, true), BatteryState::Full);
        assert_eq!(
            battery_state(false, false, 100, true),
            BatteryState::Discharging
        );
        assert_eq!(
            battery_state(false, true, 80, false),
            BatteryState::Discharging
        );
        assert_eq!(
            battery_state(false, false, 50, false),
            BatteryState::Discharging
        );
    }

    #[test]
    fn battery_from_iops_maps_eta_and_state() {
        let charging = battery_from_iops(Some(60), Some(100), true, true, false, Some(85))
            .expect("充电中有电池");
        assert_eq!(charging.time_to_full_min, Some(85));
        assert_eq!(charging.state, BatteryState::Charging);
        assert_eq!(charging.percent, 60);

        // -1 / 0 / 超大 → None（不显示 0 分钟）
        for raw in [Some(-1), Some(0), Some(65_535), None] {
            let stats = battery_from_iops(Some(60), Some(100), true, true, false, raw).unwrap();
            assert_eq!(stats.time_to_full_min, None, "raw={raw:?}");
            assert_eq!(stats.state, BatteryState::Charging);
        }

        let full =
            battery_from_iops(Some(100), Some(100), false, true, true, Some(30)).expect("充满");
        assert_eq!(full.state, BatteryState::Full);
        assert_eq!(full.time_to_full_min, None, "非充电不采用充电 ETA");

        let discharging =
            battery_from_iops(Some(40), Some(100), false, false, false, None).expect("放电");
        assert_eq!(discharging.state, BatteryState::Discharging);

        assert!(battery_from_iops(None, Some(100), false, false, false, None).is_none());
        assert!(battery_from_iops(Some(50), Some(0), false, false, false, None).is_none());
    }

    #[test]
    fn battery_stats_old_json_defaults_new_fields() {
        let old = r#"{"percent":88,"charging":true,"on_ac":true}"#;
        let stats: BatteryStats = serde_json::from_str(old).unwrap();
        assert_eq!(stats.time_to_full_min, None);
        assert_eq!(stats.state, BatteryState::Discharging);
        let json = serde_json::to_value(BatteryStats {
            percent: 60,
            charging: true,
            on_ac: true,
            time_to_full_min: Some(45),
            state: BatteryState::Charging,
        })
        .unwrap();
        assert_eq!(json["time_to_full_min"], 45);
        assert_eq!(json["state"], "charging");
    }

    #[test]
    fn thermal_degrades_to_none_and_drops_invalid() {
        assert_eq!(thermal_stats(None, None), None);
        assert_eq!(thermal_stats(Some(0.0), None), None, "0°C 是无效读数");
        assert_eq!(thermal_stats(Some(200.0), None), None);
        let stats = thermal_stats(Some(58.5), Some(4.2)).expect("有温度");
        assert_eq!(stats.cpu_temp_c, Some(58.5));
        assert_eq!(stats.gpu_power_w, Some(4.2));
    }

    #[test]
    fn load_average_from_raw() {
        let load = load_from_raw(Some([2.5, 1.75, 1.0]));
        assert!((load.one - 2.5).abs() < f32::EPSILON);
        assert!((load.five - 1.75).abs() < f32::EPSILON);
        assert!((load.fifteen - 1.0).abs() < f32::EPSILON);
        assert_eq!(load_from_raw(None), LoadAverage::default());
    }

    #[test]
    fn disk_stats_carry_capacity() {
        let rates = DiskRates {
            read_bps: 1.0,
            write_bps: 2.0,
            iops: Some(3.0),
            busy_percent: Some(12.5),
        };
        let stats = disk_stats(rates, 100, 400);
        assert_eq!((stats.used, stats.total), (100, 400));
        assert_eq!(stats.iops, Some(3.0));
        assert_eq!(stats.busy_percent, Some(12.5));
    }

    #[test]
    fn disk_busy_percent_uses_total_time_delta_and_clamps() {
        let prev = [counters_busy(1, 2_000_000_000)];
        let now = [counters_busy(1, 2_250_000_000)];
        let busy = disk_rates(&prev, &now, 1_000)
            .busy_percent
            .expect("有计时字段应给出忙时");
        assert!((busy - 25.0).abs() < 0.01, "busy={busy}");
        // 计时增量超过墙钟（多设备并发/时钟粒度）夹紧到 100。
        let hot = disk_rates(&prev, &[counters_busy(1, 5_000_000_000)], 1_000);
        assert_eq!(hot.busy_percent, Some(100.0));
        // 没有计时字段 → None（不是假 0）。
        assert_eq!(
            disk_rates(
                &[counters(1, 0, 0, 0, 0)],
                &[counters(1, 1, 1, 1, 1)],
                1_000
            )
            .busy_percent,
            None
        );
        // 零间隔不出忙时。
        assert_eq!(disk_rates(&prev, &now, 0).busy_percent, None);
    }

    #[test]
    fn gpu_freq_weights_active_state_residencies() {
        let states = |items: &[(&str, i64)]| -> Vec<(String, i64)> {
            items
                .iter()
                .map(|(name, value)| (name.to_string(), *value))
                .collect()
        };
        // OFF 不参与；P1=388.8 / P2=486 两档各占一半 → 437.4 → 437。
        let two = states(&[("OFF", 9_000), ("P1", 500), ("P2", 500)]);
        assert_eq!(gpu_freq_mhz(&two, &[388, 486]), Some(437));
        // 只有 P1 有驻留：最低频（不是 0）。
        let idle = states(&[("OFF", 9_000), ("P1", 100), ("P2", 0)]);
        assert_eq!(gpu_freq_mhz(&idle, &[388, 486]), Some(388));
        // 没有活动驻留 / 没有频率表 / 状态数量不够 → None。
        assert_eq!(gpu_freq_mhz(&states(&[("OFF", 100)]), &[388]), None);
        assert_eq!(gpu_freq_mhz(&states(&[("P1", 0)]), &[388]), None);
        assert_eq!(gpu_freq_mhz(&two, &[]), None);
        assert_eq!(gpu_freq_mhz(&states(&[("P1", 100)]), &[388, 486]), None);
        // IDLE / DOWN 同样跳过。
        let down = states(&[("DOWN", 10), ("IDLE", 10), ("P1", 100)]);
        assert_eq!(gpu_freq_mhz(&down, &[600]), Some(600));
    }

    #[test]
    fn gpu_temp_and_energy_helpers_reject_garbage() {
        assert_eq!(gpu_temp_average(&[]), None);
        assert_eq!(gpu_temp_average(&[0.0, 200.0, f32::NAN]), None);
        assert_eq!(gpu_temp_average(&[50.0, 60.0, 0.0, 200.0]), Some(55.0));
        assert_eq!(energy_to_joules(1_000.0, "mJ"), Some(1.0));
        assert_eq!(energy_to_joules(1_000_000.0, "uJ"), Some(1.0));
        assert_eq!(energy_to_joules(1_000_000_000.0, "nJ"), Some(1.0));
        assert_eq!(energy_to_joules(1.0, "W"), None);
        assert_eq!(energy_to_joules(f64::NAN, "nJ"), None);
        assert_eq!(power_w_from_energy(1.0, 1_000), Some(1.0));
        assert_eq!(power_w_from_energy(1.0, 0), None);
        assert_eq!(power_w_from_energy(-1.0, 1_000), None);
        assert_eq!(power_w_from_energy(2_000.0, 1_000), None);
    }

    #[test]
    fn process_gpu_ratio_diffs_cumulative_ns_over_wall_time() {
        // 250ms 窗口里用了 50ms GPU → 20%。
        let ratio = process_gpu_ratio(1_000_000_000, 1_050_000_000, 250).unwrap();
        assert!((ratio - 0.2).abs() < 0.001, "ratio={ratio}");
        assert_eq!(
            process_gpu_ratio(5, 5, 250),
            Some(0.0),
            "没有增量是 0 而不是 None"
        );
        assert_eq!(process_gpu_ratio(10, 5, 250), Some(0.0), "计数器回退按 0");
        assert_eq!(
            process_gpu_ratio(0, 999_000_000, 250),
            Some(1.0),
            "超过墙钟夹紧到 1"
        );
        assert_eq!(process_gpu_ratio(0, 999_000_000, 0), None);
    }

    #[test]
    fn gpu_and_disk_new_fields_are_serde_default() {
        let gpu: GpuStats =
            serde_json::from_str(r#"{"usage":0.5,"mem_used":10,"mem_total":20}"#).unwrap();
        assert_eq!((gpu.freq_mhz, gpu.temp_c), (None, None));
        let filled = GpuStats {
            freq_mhz: Some(777),
            temp_c: Some(52.5),
            ..gpu
        };
        let json = serde_json::to_value(filled).unwrap();
        assert_eq!(json["freq_mhz"], 777);
        assert_eq!(json["temp_c"], 52.5);
        assert_eq!(serde_json::from_value::<GpuStats>(json).unwrap(), filled);

        let disk: DiskStats = serde_json::from_str(
            r#"{"read_bps":1.0,"write_bps":2.0,"iops":null,"used":1,"total":2}"#,
        )
        .unwrap();
        assert_eq!(disk.busy_percent, None);
        let busy = DiskStats {
            busy_percent: Some(37.5),
            ..disk
        };
        let json = serde_json::to_value(busy).unwrap();
        assert_eq!(json["busy_percent"], 37.5);
        assert_eq!(serde_json::from_value::<DiskStats>(json).unwrap(), busy);
    }
}
