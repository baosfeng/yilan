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

/// 采样断档阈值：相邻两次评估间隔超过它就不再算「连续越线」。
pub const MAX_GAP_MS: u64 = 5_000;

/// 可告警的系统指标。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AlertMetric {
    Cpu,
    Memory,
    DiskFree,
    Thermal,
}

impl AlertMetric {
    pub const ALL: [AlertMetric; 4] = [
        AlertMetric::Cpu,
        AlertMetric::Memory,
        AlertMetric::DiskFree,
        AlertMetric::Thermal,
    ];

    /// 稳定 id：节流键、日志与设置页共用（键名一经冻结不改）。
    pub const fn as_str(self) -> &'static str {
        match self {
            AlertMetric::Cpu => "cpu",
            AlertMetric::Memory => "memory",
            AlertMetric::DiskFree => "diskFree",
            AlertMetric::Thermal => "thermal",
        }
    }

    /// 指标名（通知正文用）。
    pub const fn label(self) -> &'static str {
        match self {
            AlertMetric::Cpu => "CPU 占用",
            AlertMetric::Memory => "内存占用",
            AlertMetric::DiskFree => "根卷剩余",
            AlertMetric::Thermal => "SoC 温度",
        }
    }

    /// 通知标题（系统通知的副标题）。
    pub const fn title(self) -> &'static str {
        match self {
            AlertMetric::Cpu => "CPU 持续偏高",
            AlertMetric::Memory => "内存占用持续偏高",
            AlertMetric::DiskFree => "磁盘剩余不足",
            AlertMetric::Thermal => "SoC 温度偏高",
        }
    }

    /// 方向是指标固有属性：磁盘看「剩余」，其余看「占用 / 温度」。
    pub const fn direction(self) -> Direction {
        match self {
            AlertMetric::DiskFree => Direction::Below,
            _ => Direction::Above,
        }
    }

    /// 数值文案：比例带 `%`，温度带 `℃`，最多一位小数。
    pub fn format_value(self, value: f64) -> String {
        let text = trim_number(value);
        match self {
            AlertMetric::Thermal => format!("{text}℃"),
            _ => format!("{text}%"),
        }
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
}

/// 一条阈值规则；`sustain_ms = 0` 表示首次越线即触发。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AlertRule {
    pub metric: AlertMetric,
    pub threshold: f64,
    pub sustain_ms: u64,
    pub cooldown_ms: u64,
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
        }
    }

    pub const fn direction(&self) -> Direction {
        self.metric.direction()
    }

    pub fn breached(&self, value: f64) -> bool {
        self.direction().breached(value, self.threshold)
    }
}

/// 一次评估的读数（已换算成百分比 / 摄氏度；`None` = 本帧拿不到，不是 0）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Reading {
    pub cpu_percent: Option<f64>,
    pub memory_percent: Option<f64>,
    pub disk_free_percent: Option<f64>,
    pub thermal_celsius: Option<f64>,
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
        }
    }

    pub fn value(&self, metric: AlertMetric) -> Option<f64> {
        let value = match metric {
            AlertMetric::Cpu => self.cpu_percent,
            AlertMetric::Memory => self.memory_percent,
            AlertMetric::DiskFree => self.disk_free_percent,
            AlertMetric::Thermal => self.thermal_celsius,
        }?;
        value.is_finite().then_some(value)
    }
}

/// 一次「应当触发」：文案与数值都在这里定，投递层不再拼字符串。
#[derive(Clone, Debug, PartialEq)]
pub struct AlertHit {
    pub metric: AlertMetric,
    /// 触发瞬间的读数
    pub value: f64,
    pub threshold: f64,
    pub sustain_ms: u64,
}

impl AlertHit {
    pub fn title(&self) -> &'static str {
        self.metric.title()
    }

    /// 正文：`CPU 占用 95%，已持续 10 秒（阈值 90%）`。
    pub fn body(&self) -> String {
        format!(
            "{} {}，已持续 {}（阈值 {}）",
            self.metric.label(),
            self.metric.format_value(self.value),
            duration_text(self.sustain_ms),
            self.metric.format_value(self.threshold)
        )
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
            let Some(value) = reading.value(rule.metric) else {
                // 缺读数：不当作恢复，只中断本轮连续计时。
                state.breach_since_ms = None;
                continue;
            };
            if !rule.breached(value) {
                state.breach_since_ms = None;
                state.latched = false;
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
