//! 系统指标阈值告警：输入连续快照序列，输出「应当触发」的那几条（纯逻辑，可单测）。
//!
//! 口径（`docs/m13-alert/01-契约.md`）：
//! - 每条规则 = 一个指标 + 阈值 + 比较方向 + 持续时长 + 冷却期；方向由指标决定
//!   （CPU / 内存 / 温度 ≥ 阈值，磁盘剩余 ≤ 阈值），不单独做键，避免出现「CPU 低于 90% 告警」这种无意义组合。
//! - 连续越线累计满持续时长才触发一次；触发后闩锁，回到阈值内才解锁，所以不会每帧重弹。
//! - 冷却期从上次触发时刻起算：恢复后立刻再次越线，也要等冷却期满。
//! - 缺读数（磁盘 / 温度不支持）不触发、清持续计时，但**不**解除闩锁——传感器掉线不算恢复。
//! - 相邻两次评估间隔超过 [`MAX_GAP_MS`]（休眠 / 进程卡住）视为断档，清掉全部持续计时，
//!   不拿睡眠时间凑满「持续 10 秒」。

use crate::metrics::MetricsSnapshot;
use crate::{SensorCategory, SensorKind, SmartStatus};

/// 采样断档阈值：相邻两次评估间隔超过它就不再算「连续越线」。
pub const MAX_GAP_MS: u64 = 5_000;

/// 可告警的系统指标。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AlertMetric {
    Cpu,
    Memory,
    DiskFree,
    Thermal,
    Swap,
    Battery,
    GpuTemp,
    FanRpm,
    GpuUsage,
    MemoryPressure,
    NetworkDown,
    SmartStatus,
}

impl AlertMetric {
    pub const ALL: [AlertMetric; 12] = [
        AlertMetric::Cpu,
        AlertMetric::Memory,
        AlertMetric::DiskFree,
        AlertMetric::Thermal,
        AlertMetric::Swap,
        AlertMetric::Battery,
        AlertMetric::GpuTemp,
        AlertMetric::FanRpm,
        AlertMetric::GpuUsage,
        AlertMetric::MemoryPressure,
        AlertMetric::NetworkDown,
        AlertMetric::SmartStatus,
    ];

    /// 稳定 id：节流键、日志与设置页共用（键名一经冻结不改）。
    pub const fn as_str(self) -> &'static str {
        match self {
            AlertMetric::Cpu => "cpu",
            AlertMetric::Memory => "memory",
            AlertMetric::DiskFree => "diskFree",
            AlertMetric::Thermal => "thermal",
            AlertMetric::Swap => "swap",
            AlertMetric::Battery => "battery",
            AlertMetric::GpuTemp => "gpuTemp",
            AlertMetric::FanRpm => "fanRpm",
            AlertMetric::GpuUsage => "gpuUsage",
            AlertMetric::MemoryPressure => "memoryPressure",
            AlertMetric::NetworkDown => "networkDown",
            AlertMetric::SmartStatus => "smartStatus",
        }
    }

    /// 指标名（通知正文用）。
    pub const fn label(self) -> &'static str {
        match self {
            AlertMetric::Cpu => "CPU 占用",
            AlertMetric::Memory => "内存占用",
            AlertMetric::DiskFree => "根卷剩余",
            AlertMetric::Thermal => "SoC 温度",
            AlertMetric::Swap => "交换空间占用",
            AlertMetric::Battery => "电池电量",
            AlertMetric::GpuTemp => "GPU 温度",
            AlertMetric::FanRpm => "风扇转速",
            AlertMetric::GpuUsage => "GPU 占用",
            AlertMetric::MemoryPressure => "内存压力",
            AlertMetric::NetworkDown => "网络连接",
            AlertMetric::SmartStatus => "SMART 磁盘健康",
        }
    }

    /// 通知标题（系统通知的副标题）。
    pub const fn title(self) -> &'static str {
        match self {
            AlertMetric::Cpu => "CPU 持续偏高",
            AlertMetric::Memory => "内存占用持续偏高",
            AlertMetric::DiskFree => "磁盘剩余不足",
            AlertMetric::Thermal => "SoC 温度偏高",
            AlertMetric::Swap => "交换空间占用偏高",
            AlertMetric::Battery => "电池电量偏低",
            AlertMetric::GpuTemp => "GPU 温度偏高",
            AlertMetric::FanRpm => "风扇转速偏低",
            AlertMetric::GpuUsage => "GPU 使用率偏高",
            AlertMetric::MemoryPressure => "内存压力偏高",
            AlertMetric::NetworkDown => "网络已断开",
            AlertMetric::SmartStatus => "SMART 磁盘健康异常",
        }
    }

    /// 恢复通知标题。
    pub const fn recovery_title(self) -> &'static str {
        match self {
            AlertMetric::Cpu => "CPU 占用已恢复",
            AlertMetric::Memory => "内存占用已恢复",
            AlertMetric::DiskFree => "磁盘剩余已恢复",
            AlertMetric::Thermal => "SoC 温度已恢复",
            AlertMetric::Swap => "交换空间占用已恢复",
            AlertMetric::Battery => "电池电量已恢复",
            AlertMetric::GpuTemp => "GPU 温度已恢复",
            AlertMetric::FanRpm => "风扇转速已恢复",
            AlertMetric::GpuUsage => "GPU 使用率已恢复",
            AlertMetric::MemoryPressure => "内存压力已恢复",
            AlertMetric::NetworkDown => "网络已恢复",
            AlertMetric::SmartStatus => "SMART 磁盘健康已恢复",
        }
    }

    /// 方向是指标固有属性：磁盘看「剩余」，其余看「占用 / 温度」。
    pub const fn direction(self) -> Direction {
        match self {
            AlertMetric::DiskFree | AlertMetric::Battery | AlertMetric::FanRpm => Direction::Below,
            _ => Direction::Above,
        }
    }

    /// 数值文案：比例带 `%`，温度带 `℃`，风扇带 ` RPM`，最多一位小数。
    pub fn format_value(self, value: f64) -> String {
        match self {
            AlertMetric::NetworkDown => return boolean_text(value, "断开", "正常"),
            AlertMetric::SmartStatus => return boolean_text(value, "异常", "正常"),
            _ => {}
        }
        let text = trim_number(value);
        match self {
            AlertMetric::Thermal | AlertMetric::GpuTemp => format!("{text}℃"),
            AlertMetric::FanRpm => format!("{text} RPM"),
            _ => format!("{text}%"),
        }
    }

    /// 布尔指标（网络断开 / SMART 异常）：值只取 0 / 1，阈值 1，正文不走百分比模板。
    pub const fn is_binary(self) -> bool {
        matches!(self, AlertMetric::NetworkDown | AlertMetric::SmartStatus)
    }
}

/// 比较方向。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// 数值 ≥ 阈值即越线（CPU / 内存 / 温度）。
    Above,
    /// 数值 ≤ 阈值即越线（磁盘剩余）。
    Below,
}

impl Direction {
    pub fn breached(self, value: f64, threshold: f64) -> bool {
        match self {
            Direction::Above => value >= threshold,
            Direction::Below => value <= threshold,
        }
    }

    /// 回差恢复：Above 需降到 `threshold - recover` 以下，Below 需升到 `threshold + recover` 以上。
    pub fn recovered(self, value: f64, threshold: f64, recover: f64) -> bool {
        let margin = if recover.is_finite() && recover > 0.0 {
            recover
        } else {
            0.0
        };
        match self {
            Direction::Above => value < threshold - margin,
            Direction::Below => value > threshold + margin,
        }
    }
}

/// 一条阈值规则；`sustain_ms = 0` 表示首次越线即触发。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AlertRule {
    pub metric: AlertMetric,
    pub threshold: f64,
    pub sustain_ms: u64,
    pub cooldown_ms: u64,
    pub enabled: bool,
    /// 回差带宽（与阈值同单位）；0 = 不再越线即恢复。
    pub recover: f64,
}

impl AlertRule {
    pub const fn new(
        metric: AlertMetric,
        threshold: f64,
        sustain_ms: u64,
        cooldown_ms: u64,
    ) -> Self {
        Self {
            metric,
            threshold,
            sustain_ms,
            cooldown_ms,
            enabled: true,
            recover: 0.0,
        }
    }

    pub const fn with_enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub const fn with_recover(mut self, recover: f64) -> Self {
        self.recover = recover;
        self
    }

    pub const fn direction(&self) -> Direction {
        self.metric.direction()
    }

    pub fn breached(&self, value: f64) -> bool {
        self.direction().breached(value, self.threshold)
    }

    pub fn recovered(&self, value: f64) -> bool {
        self.direction()
            .recovered(value, self.threshold, self.recover)
    }
}

/// 一次评估的读数（已换算成百分比 / 摄氏度；`None` = 本帧拿不到，不是 0）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Reading {
    pub cpu_percent: Option<f64>,
    pub memory_percent: Option<f64>,
    pub disk_free_percent: Option<f64>,
    pub thermal_celsius: Option<f64>,
    /// swap 已用 / 总量（%）；无 swap 或读不到为 None
    pub swap_percent: Option<f64>,
    /// 电池电量 0..=100；无电池为 None
    pub battery_percent: Option<f64>,
    /// GPU 温度传感器最大值；拿不到为 None
    pub gpu_temp_celsius: Option<f64>,
    /// 所有风扇的最小转速；无风扇为 None
    pub fan_rpm: Option<f64>,
    /// GPU 利用率 0..=100；无 GPU 或读不到为 None
    pub gpu_usage_percent: Option<f64>,
    /// 内存压力 0..=100；读不到为 None
    pub memory_pressure_percent: Option<f64>,
    /// 默认路由缺失（true=断开）；无法探测为 None
    pub network_down: Option<bool>,
    /// SMART 状态；拿不到为 None（Unknown / Unsupported 不映射成 0）
    pub smart_status: Option<SmartStatus>,
}

impl Reading {
    /// 快照 → 读数；容量或温度拿不到时对应项为 `None`（不塞假 0）。
    pub fn from_snapshot(snapshot: &MetricsSnapshot) -> Self {
        Self {
            cpu_percent: snapshot
                .cpu
                .is_finite()
                .then(|| f64::from(snapshot.cpu) * 100.0),
            memory_percent: (snapshot.mem_total > 0)
                .then(|| f64::from(snapshot.mem_ratio()) * 100.0),
            disk_free_percent: snapshot.disk.filter(|disk| disk.total > 0).map(|disk| {
                (disk.total.saturating_sub(disk.used)) as f64 / disk.total as f64 * 100.0
            }),
            thermal_celsius: snapshot
                .thermal
                .and_then(|thermal| thermal.cpu_temp_c)
                .map(f64::from),
            swap_percent: snapshot
                .memory
                .swap_used_bytes
                .zip(snapshot.memory.swap_total_bytes)
                .filter(|(_, total)| *total > 0)
                .map(|(used, total)| used.min(total) as f64 / total as f64 * 100.0),
            battery_percent: snapshot.battery.map(|battery| f64::from(battery.percent)),
            gpu_temp_celsius: snapshot.sensors.as_ref().and_then(|sensors| {
                sensors
                    .sensors
                    .iter()
                    .filter(|sensor| {
                        sensor.category == SensorCategory::Gpu
                            && sensor.kind == SensorKind::Temperature
                    })
                    .filter_map(|sensor| sensor.value)
                    .filter(|value| value.is_finite())
                    .map(f64::from)
                    .reduce(f64::max)
            }),
            fan_rpm: snapshot.sensors.as_ref().and_then(|sensors| {
                sensors
                    .fans
                    .iter()
                    .filter_map(|fan| fan.rpm)
                    .map(f64::from)
                    .reduce(f64::min)
            }),
            gpu_usage_percent: snapshot.gpu.and_then(|gpu| {
                let value = f64::from(gpu.usage) * 100.0;
                value.is_finite().then_some(value)
            }),
            memory_pressure_percent: snapshot
                .memory
                .pressure_percent
                .map(f64::from)
                .filter(|value| value.is_finite()),
            // 网络与 SMART 不在 MetricsSnapshot 里，由桌面采样循环用 with_* 填入。
            network_down: None,
            smart_status: None,
        }
    }

    /// 填入默认路由探测结果（`Some(true)` = 断开）。
    pub fn with_network_down(mut self, network_down: Option<bool>) -> Self {
        self.network_down = network_down;
        self
    }

    /// 填入 SMART 探针读数；Unknown / Unsupported 在 `value` 里映射为 None。
    pub fn with_smart_status(mut self, smart_status: Option<SmartStatus>) -> Self {
        self.smart_status = smart_status;
        self
    }

    pub fn value(&self, metric: AlertMetric) -> Option<f64> {
        let value = match metric {
            AlertMetric::Cpu => self.cpu_percent,
            AlertMetric::Memory => self.memory_percent,
            AlertMetric::DiskFree => self.disk_free_percent,
            AlertMetric::Thermal => self.thermal_celsius,
            AlertMetric::Swap => self.swap_percent,
            AlertMetric::Battery => self.battery_percent,
            AlertMetric::GpuTemp => self.gpu_temp_celsius,
            AlertMetric::FanRpm => self.fan_rpm,
            AlertMetric::GpuUsage => self.gpu_usage_percent,
            AlertMetric::MemoryPressure => self.memory_pressure_percent,
            AlertMetric::NetworkDown => self.network_down.map(|down| if down { 1.0 } else { 0.0 }),
            AlertMetric::SmartStatus => self.smart_status.and_then(smart_status_value),
        }?;
        value.is_finite().then_some(value)
    }
}

/// SMART 只有「确认失败 / 确认健康」才参与告警；Unknown / Unsupported 是缺数据。
fn smart_status_value(status: SmartStatus) -> Option<f64> {
    match status {
        SmartStatus::Failing => Some(1.0),
        SmartStatus::Verified => Some(0.0),
        SmartStatus::Unsupported | SmartStatus::Unknown => None,
    }
}

/// 告警事件类型：触发或恢复。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlertKind {
    Triggered,
    Recovered,
}

/// 一次「应当触发」：文案与数值都在这里定，投递层不再拼字符串。
#[derive(Clone, Debug, PartialEq)]
pub struct AlertHit {
    pub metric: AlertMetric,
    /// 触发瞬间的读数
    pub value: f64,
    pub threshold: f64,
    pub sustain_ms: u64,
    pub kind: AlertKind,
}

impl AlertHit {
    pub fn title(&self) -> &'static str {
        match self.kind {
            AlertKind::Triggered => self.metric.title(),
            AlertKind::Recovered => self.metric.recovery_title(),
        }
    }

    /// 正文：`CPU 占用 95%，已持续 10 秒（阈值 90%）`。
    pub fn body(&self) -> String {
        if self.metric.is_binary() {
            return match self.kind {
                AlertKind::Triggered => format!(
                    "{}，已持续 {}（判定阈值：{}）",
                    self.title(),
                    duration_text(self.sustain_ms),
                    self.metric.format_value(self.threshold)
                ),
                AlertKind::Recovered => format!("{}，告警解除", self.title()),
            };
        }
        match self.kind {
            AlertKind::Triggered => format!(
                "{} {}，已持续 {}（阈值 {}）",
                self.metric.label(),
                self.metric.format_value(self.value),
                duration_text(self.sustain_ms),
                self.metric.format_value(self.threshold)
            ),
            AlertKind::Recovered => {
                let (relation, verb) = match self.metric.direction() {
                    Direction::Above => ("以下", "回落至"),
                    Direction::Below => ("以上", "回升至"),
                };
                format!(
                    "{} {}，已{}阈值 {} {}，告警解除",
                    self.metric.label(),
                    self.metric.format_value(self.value),
                    verb,
                    self.metric.format_value(self.threshold),
                    relation
                )
            }
        }
    }
}

/// 单条规则的运行态。
#[derive(Clone, Copy, Debug, Default)]
struct RuleState {
    /// 本轮连续越线的起点（未越线为 None）
    breach_since_ms: Option<u64>,
    /// 已触发且未恢复：阻止同一次越线重复投递
    latched: bool,
    /// 上次触发时刻（冷却期起点）
    last_fire_ms: Option<u64>,
}

/// 阈值告警引擎：持有规则与每条规则的连续越线状态。
#[derive(Clone, Debug)]
pub struct AlertEngine {
    rules: Vec<AlertRule>,
    states: Vec<RuleState>,
    last_update_ms: Option<u64>,
}

impl AlertEngine {
    pub fn new(rules: Vec<AlertRule>) -> Self {
        let states = vec![RuleState::default(); rules.len()];
        Self {
            rules,
            states,
            last_update_ms: None,
        }
    }

    pub fn rules(&self) -> &[AlertRule] {
        &self.rules
    }

    /// 评估一帧；返回本帧应当投递的告警（通常为空）。`now_ms` 由调用方给，便于单测。
    pub fn update(&mut self, reading: &Reading, now_ms: u64) -> Vec<AlertHit> {
        if self
            .last_update_ms
            .is_some_and(|last| now_ms < last || now_ms - last > MAX_GAP_MS)
        {
            for state in &mut self.states {
                state.breach_since_ms = None;
            }
        }
        self.last_update_ms = Some(now_ms);

        let mut hits = Vec::new();
        for (rule, state) in self.rules.iter().zip(self.states.iter_mut()) {
            if !rule.enabled {
                state.breach_since_ms = None;
                state.latched = false;
                continue;
            }
            let Some(value) = reading.value(rule.metric) else {
                // 缺读数：不当作恢复，只中断本轮连续计时。
                state.breach_since_ms = None;
                continue;
            };
            if state.latched {
                if rule.recovered(value) {
                    state.latched = false;
                    state.breach_since_ms = None;
                    hits.push(AlertHit {
                        metric: rule.metric,
                        value,
                        threshold: rule.threshold,
                        sustain_ms: rule.sustain_ms,
                        kind: AlertKind::Recovered,
                    });
                } else if !rule.breached(value) {
                    // 回差带内：保持闩锁，但连续越线已断。
                    state.breach_since_ms = None;
                }
                continue;
            }
            if !rule.breached(value) {
                state.breach_since_ms = None;
                continue;
            }
            let since = *state.breach_since_ms.get_or_insert(now_ms);
            if state.latched || now_ms.saturating_sub(since) < rule.sustain_ms {
                continue;
            }
            if state
                .last_fire_ms
                .is_some_and(|last| now_ms.saturating_sub(last) < rule.cooldown_ms)
            {
                continue;
            }
            state.latched = true;
            state.last_fire_ms = Some(now_ms);
            hits.push(AlertHit {
                metric: rule.metric,
                value,
                threshold: rule.threshold,
                sustain_ms: rule.sustain_ms,
                kind: AlertKind::Triggered,
            });
        }
        hits
    }
}

/// 数字去尾零：`95.0 → "95"`、`92.34 → "92.3"`。
fn trim_number(value: f64) -> String {
    if !value.is_finite() {
        return "—".to_string();
    }
    let rounded = (value * 10.0).round() / 10.0;
    if (rounded - rounded.round()).abs() < f64::EPSILON {
        format!("{:.0}", rounded)
    } else {
        format!("{rounded:.1}")
    }
}

/// 布尔值文案：≥0.5 取 on 文案，其余取 off；非有限给占位符。
fn boolean_text(value: f64, on: &str, off: &str) -> String {
    if !value.is_finite() {
        return "—".to_string();
    }
    if value >= 0.5 { on } else { off }.to_string()
}

/// 时长文案：`10 秒` / `1.5 秒` / `500 毫秒`。
pub fn duration_text(ms: u64) -> String {
    if ms < 1_000 {
        format!("{ms} 毫秒")
    } else {
        let seconds = ms / 1_000;
        if seconds * 1_000 == ms {
            format!("{seconds} 秒")
        } else {
            format!("{:.1} 秒", ms as f64 / 1_000.0)
        }
    }
}

#[cfg(test)]
mod tests;
