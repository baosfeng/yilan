//! 系统指标告警的阈值 / 持续时长 / 冷却期（`notify.systemAlertRules.*`，M13.5；M16.2 扩展）。
//!
//! 为什么不是 `notify.systemAlert.threshold`：`notify.systemAlert` 这个对象已经是事件四列
//! （enabled / sound / presentation / haptic，落在 `NotifySettings::events` 的 flatten map 里），
//! 再往里塞阈值会被 `EventConfig` 吞掉、序列化时丢字段。阈值留在同组前缀下的独立子树。

use serde::{Deserialize, Serialize};

use super::{clamp_f64, Normalize};
use crate::system_alert::{AlertMetric, AlertRule};

/// 持续时长上限（10 分钟）：再长就不像「持续告警」了。
pub const MAX_SUSTAIN_MS: u64 = 600_000;
/// 冷却期上限（24 小时）。
pub const MAX_COOLDOWN_MS: u64 = 86_400_000;

/// 单条规则的数值设置（M16.2 新增 `enabled` / `recover` / `cooldown`）。
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AlertThreshold {
    /// CPU / 内存 / 交换 / 磁盘剩余 / 电池用百分比，温度用摄氏度，风扇用 RPM
    pub threshold: f64,
    /// 连续越线多久才触发（毫秒）
    pub sustain: u64,
    /// 是否启用本条规则；旧配置缺该字段按 true 补齐（旧 4 条保持启用）
    pub enabled: bool,
    /// 回差带宽（与阈值同单位）：Above 降到 threshold-recover 以下、Below 升到 threshold+recover 以上才恢复
    pub recover: f64,
    /// 0 = 沿用全局 `cooldown`；>0 = 本条规则独立冷却期（毫秒）
    pub cooldown: u64,
}

impl Default for AlertThreshold {
    fn default() -> Self {
        Self {
            threshold: 90.0,
            sustain: 10_000,
            enabled: true,
            recover: 0.0,
            cooldown: 0,
        }
    }
}

impl AlertThreshold {
    const fn new(threshold: f64, sustain: u64, enabled: bool, recover: f64) -> Self {
        Self {
            threshold,
            sustain,
            enabled,
            recover,
            cooldown: 0,
        }
    }

    fn normalize(&mut self, fallback: f64, min: f64, max: f64, recover_max: f64) {
        self.threshold = clamp_f64(self.threshold, min, max, fallback);
        self.sustain = self.sustain.min(MAX_SUSTAIN_MS);
        self.recover = clamp_f64(self.recover, 0.0, recover_max, 0.0);
        self.cooldown = self.cooldown.min(MAX_COOLDOWN_MS);
    }
}

fn cpu() -> AlertThreshold {
    AlertThreshold::new(90.0, 10_000, true, 0.0)
}

fn memory() -> AlertThreshold {
    AlertThreshold::new(90.0, 10_000, true, 0.0)
}

fn disk_free() -> AlertThreshold {
    AlertThreshold::new(10.0, 10_000, true, 0.0)
}

fn thermal() -> AlertThreshold {
    AlertThreshold::new(95.0, 10_000, true, 0.0)
}

fn swap() -> AlertThreshold {
    AlertThreshold::new(80.0, 10_000, false, 5.0)
}

fn battery() -> AlertThreshold {
    AlertThreshold::new(20.0, 10_000, false, 5.0)
}

fn gpu_temp() -> AlertThreshold {
    AlertThreshold::new(95.0, 10_000, false, 5.0)
}

fn fan_rpm() -> AlertThreshold {
    AlertThreshold::new(100.0, 10_000, false, 100.0)
}

fn gpu_usage() -> AlertThreshold {
    AlertThreshold::new(90.0, 10_000, false, 5.0)
}

fn memory_pressure() -> AlertThreshold {
    AlertThreshold::new(80.0, 10_000, false, 5.0)
}

fn network_down() -> AlertThreshold {
    AlertThreshold::new(1.0, 10_000, false, 0.0)
}

fn smart_status() -> AlertThreshold {
    AlertThreshold::new(1.0, 10_000, false, 0.0)
}

fn cooldown() -> u64 {
    300_000
}

/// 十二条规则 + 全局冷却期；键名与 `docs/m16/sys-alerts.md`（前 8 条）及
/// `docs/m16/m164-extra-alerts.md`（后 4 条）一一对应。
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SystemAlertRules {
    #[serde(default = "cpu")]
    pub cpu: AlertThreshold,
    #[serde(default = "memory")]
    pub memory: AlertThreshold,
    #[serde(default = "disk_free")]
    pub disk_free: AlertThreshold,
    #[serde(default = "thermal")]
    pub thermal: AlertThreshold,
    #[serde(default = "swap")]
    pub swap: AlertThreshold,
    #[serde(default = "battery")]
    pub battery: AlertThreshold,
    #[serde(default = "gpu_temp")]
    pub gpu_temp: AlertThreshold,
    #[serde(default = "fan_rpm")]
    pub fan_rpm: AlertThreshold,
    #[serde(default = "gpu_usage")]
    pub gpu_usage: AlertThreshold,
    #[serde(default = "memory_pressure")]
    pub memory_pressure: AlertThreshold,
    #[serde(default = "network_down")]
    pub network_down: AlertThreshold,
    #[serde(default = "smart_status")]
    pub smart_status: AlertThreshold,
    /// 两条告警的最小间隔；恢复后再次越线也要等满它（引擎侧执行）
    #[serde(default = "cooldown")]
    pub cooldown: u64,
}

impl Default for SystemAlertRules {
    fn default() -> Self {
        Self {
            cpu: cpu(),
            memory: memory(),
            disk_free: disk_free(),
            thermal: thermal(),
            swap: swap(),
            battery: battery(),
            gpu_temp: gpu_temp(),
            fan_rpm: fan_rpm(),
            gpu_usage: gpu_usage(),
            memory_pressure: memory_pressure(),
            network_down: network_down(),
            smart_status: smart_status(),
            cooldown: cooldown(),
        }
    }
}

impl SystemAlertRules {
    /// 设置 → 引擎规则（方向由指标决定，见 `AlertMetric::direction`）。
    pub fn rules(&self) -> Vec<AlertRule> {
        AlertMetric::ALL
            .iter()
            .map(|metric| {
                let rule = self.threshold(*metric);
                let cooldown = if rule.cooldown > 0 {
                    rule.cooldown
                } else {
                    self.cooldown
                };
                AlertRule::new(*metric, rule.threshold, rule.sustain, cooldown)
                    .with_enabled(rule.enabled)
                    .with_recover(rule.recover)
            })
            .collect()
    }

    pub fn threshold(&self, metric: AlertMetric) -> AlertThreshold {
        match metric {
            AlertMetric::Cpu => self.cpu,
            AlertMetric::Memory => self.memory,
            AlertMetric::DiskFree => self.disk_free,
            AlertMetric::Thermal => self.thermal,
            AlertMetric::Swap => self.swap,
            AlertMetric::Battery => self.battery,
            AlertMetric::GpuTemp => self.gpu_temp,
            AlertMetric::FanRpm => self.fan_rpm,
            AlertMetric::GpuUsage => self.gpu_usage,
            AlertMetric::MemoryPressure => self.memory_pressure,
            AlertMetric::NetworkDown => self.network_down,
            AlertMetric::SmartStatus => self.smart_status,
        }
    }
}

impl Normalize for SystemAlertRules {
    fn normalize(&mut self) {
        self.cpu.normalize(90.0, 10.0, 100.0, 100.0);
        self.memory.normalize(90.0, 10.0, 100.0, 100.0);
        // 磁盘看「剩余」，阈值 1–100%，1% 以下才有意义。
        self.disk_free.normalize(10.0, 1.0, 100.0, 100.0);
        self.thermal.normalize(95.0, 30.0, 120.0, 90.0);
        self.swap.normalize(80.0, 10.0, 100.0, 100.0);
        self.battery.normalize(20.0, 0.0, 100.0, 100.0);
        self.gpu_temp.normalize(95.0, 30.0, 120.0, 90.0);
        self.fan_rpm.normalize(100.0, 0.0, 10_000.0, 10_000.0);
        self.gpu_usage.normalize(90.0, 10.0, 100.0, 100.0);
        self.memory_pressure.normalize(80.0, 10.0, 100.0, 100.0);
        // 布尔指标：0 / 1 两档；阈值 1 表示「异常 / 断开」。
        self.network_down.normalize(1.0, 0.0, 1.0, 1.0);
        self.smart_status.normalize(1.0, 0.0, 1.0, 1.0);
        self.cooldown = self.cooldown.min(MAX_COOLDOWN_MS);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system_alert::Direction;

    #[test]
    fn defaults_match_contract() {
        let rules = SystemAlertRules::default();
        assert_eq!(rules.cpu.threshold, 90.0);
        assert_eq!(rules.memory.threshold, 90.0);
        assert_eq!(rules.disk_free.threshold, 10.0);
        assert_eq!(rules.thermal.threshold, 95.0);
        assert_eq!(rules.cpu.sustain, 10_000);
        assert_eq!(rules.cooldown, 300_000);
        // 旧 4 条默认启用、无回差；新 4 条默认关。
        assert!(rules.cpu.enabled && rules.memory.enabled);
        assert!(rules.disk_free.enabled && rules.thermal.enabled);
        assert!(!rules.swap.enabled && !rules.battery.enabled);
        assert!(!rules.gpu_temp.enabled && !rules.fan_rpm.enabled);
        assert_eq!(rules.swap.threshold, 80.0);
        assert_eq!(rules.battery.threshold, 20.0);
        assert_eq!(rules.gpu_temp.threshold, 95.0);
        assert_eq!(rules.fan_rpm.threshold, 100.0);
        assert_eq!(rules.swap.recover, 5.0);
        assert_eq!(rules.fan_rpm.recover, 100.0);
        // M16.4 新增 4 条默认关；阈值 / 回差见 docs/m16/m164-extra-alerts.md §1。
        assert!(!rules.gpu_usage.enabled && !rules.memory_pressure.enabled);
        assert!(!rules.network_down.enabled && !rules.smart_status.enabled);
        assert_eq!(rules.gpu_usage.threshold, 90.0);
        assert_eq!(rules.memory_pressure.threshold, 80.0);
        assert_eq!(rules.network_down.threshold, 1.0);
        assert_eq!(rules.smart_status.threshold, 1.0);
        assert_eq!(rules.gpu_usage.recover, 5.0);
        assert_eq!(rules.memory_pressure.recover, 5.0);
        assert_eq!(rules.network_down.recover, 0.0);
        assert_eq!(rules.smart_status.recover, 0.0);
        assert_eq!(rules.gpu_usage.sustain, 10_000);
        assert_eq!(rules.smart_status.cooldown, 0);
    }

    #[test]
    fn rules_carry_metric_direction_and_cooldown() {
        let rules = SystemAlertRules::default().rules();
        assert_eq!(rules.len(), 12);
        let cpu = rules.iter().find(|r| r.metric == AlertMetric::Cpu).unwrap();
        assert!(cpu.breached(90.0), "达到阈值即越线");
        assert!(cpu.enabled);
        let disk = rules
            .iter()
            .find(|r| r.metric == AlertMetric::DiskFree)
            .unwrap();
        assert!(disk.breached(9.9), "剩余低于阈值越线");
        assert!(!disk.breached(20.0));
        assert!(rules.iter().all(|rule| rule.cooldown_ms == 300_000));
        let swap = rules
            .iter()
            .find(|r| r.metric == AlertMetric::Swap)
            .unwrap();
        assert!(!swap.enabled, "新指标默认关");
        assert_eq!(swap.recover, 5.0);
        for metric in [
            AlertMetric::GpuUsage,
            AlertMetric::MemoryPressure,
            AlertMetric::NetworkDown,
            AlertMetric::SmartStatus,
        ] {
            let rule = rules.iter().find(|r| r.metric == metric).unwrap();
            assert!(!rule.enabled, "M16.4 新指标默认关：{}", metric.as_str());
            assert_eq!(rule.direction(), Direction::Above);
            assert_eq!(rule.cooldown_ms, 300_000, "0 = 沿用全局冷却");
        }
    }

    #[test]
    fn per_rule_cooldown_overrides_global_only_when_positive() {
        let mut settings = SystemAlertRules::default();
        settings.cpu.cooldown = 60_000;
        settings.cooldown = 300_000;
        let rules = settings.rules();
        let cpu = rules.iter().find(|r| r.metric == AlertMetric::Cpu).unwrap();
        assert_eq!(cpu.cooldown_ms, 60_000);
        let memory = rules
            .iter()
            .find(|r| r.metric == AlertMetric::Memory)
            .unwrap();
        assert_eq!(memory.cooldown_ms, 300_000, "0 沿用全局");
        settings.cooldown = 0;
        let rules = settings.rules();
        let memory = rules
            .iter()
            .find(|r| r.metric == AlertMetric::Memory)
            .unwrap();
        assert_eq!(memory.cooldown_ms, 0, "全局 0 = 无冷却");
    }

    #[test]
    fn partial_object_keeps_per_metric_defaults() {
        let parsed: SystemAlertRules =
            serde_json::from_str(r#"{ "cpu": { "threshold": 75 } }"#).unwrap();
        assert_eq!(parsed.cpu.threshold, 75.0);
        assert_eq!(parsed.cpu.sustain, 10_000, "缺 sustain 回落默认");
        assert!(parsed.cpu.enabled, "缺 enabled 的旧配置保持启用");
        assert_eq!(parsed.cpu.recover, 0.0);
        assert_eq!(parsed.cpu.cooldown, 0);
        assert_eq!(parsed.disk_free.threshold, 10.0, "磁盘不用 CPU 的默认值");
        assert_eq!(parsed.thermal.threshold, 95.0);
        assert_eq!(parsed.swap.threshold, 80.0);
        assert!(!parsed.swap.enabled, "整项缺省的新指标默认关");
        assert_eq!(parsed.swap.recover, 5.0);
        assert_eq!(parsed.gpu_usage.threshold, 90.0);
        assert_eq!(parsed.gpu_usage.recover, 5.0);
        assert_eq!(parsed.memory_pressure.threshold, 80.0);
        assert!(!parsed.memory_pressure.enabled);
        assert_eq!(parsed.network_down.threshold, 1.0);
        assert_eq!(parsed.smart_status.threshold, 1.0);
        assert!(!parsed.network_down.enabled && !parsed.smart_status.enabled);
    }

    #[test]
    fn normalize_clamps_every_rule() {
        let mut rules = SystemAlertRules {
            cpu: AlertThreshold::new(300.0, 9_999_999, true, 500.0),
            memory: AlertThreshold {
                threshold: f64::NAN,
                recover: f64::NAN,
                ..AlertThreshold::new(10_000.0, 10_000, true, 0.0)
            },
            disk_free: AlertThreshold::new(0.0, 10_000, true, 0.0),
            thermal: AlertThreshold::new(-5.0, 10_000, true, 0.0),
            swap: AlertThreshold::new(0.0, 10_000, false, -5.0),
            battery: AlertThreshold::new(200.0, 10_000, false, 200.0),
            gpu_temp: AlertThreshold::new(0.0, 10_000, false, 500.0),
            fan_rpm: AlertThreshold {
                cooldown: u64::MAX,
                ..AlertThreshold::new(99_999.0, 10_000, false, 99_999.0)
            },
            gpu_usage: AlertThreshold::new(0.0, 10_000, false, -5.0),
            memory_pressure: AlertThreshold::new(f64::NAN, 10_000, false, 500.0),
            network_down: AlertThreshold::new(9.0, 10_000, false, 9.0),
            smart_status: AlertThreshold::new(-1.0, 10_000, false, -1.0),
            cooldown: u64::MAX,
        };
        rules.normalize();
        assert_eq!(rules.cpu.threshold, 100.0);
        assert_eq!(rules.cpu.sustain, MAX_SUSTAIN_MS);
        assert_eq!(rules.cpu.recover, 100.0);
        assert_eq!(rules.memory.threshold, 90.0, "NaN 回落默认");
        assert_eq!(rules.memory.recover, 0.0, "NaN 回差回落 0");
        assert_eq!(rules.disk_free.threshold, 1.0);
        assert_eq!(rules.thermal.threshold, 30.0);
        assert_eq!(rules.swap.threshold, 10.0);
        assert_eq!(rules.swap.recover, 0.0);
        assert_eq!(rules.battery.threshold, 100.0);
        assert_eq!(rules.battery.recover, 100.0);
        assert_eq!(rules.gpu_temp.threshold, 30.0);
        assert_eq!(rules.gpu_temp.recover, 90.0);
        assert_eq!(rules.fan_rpm.threshold, 10_000.0);
        assert_eq!(rules.fan_rpm.recover, 10_000.0);
        assert_eq!(rules.fan_rpm.cooldown, MAX_COOLDOWN_MS);
        assert_eq!(rules.gpu_usage.threshold, 10.0, "低于下限夹到 10");
        assert_eq!(rules.gpu_usage.recover, 0.0, "负回差夹到 0");
        assert_eq!(rules.memory_pressure.threshold, 80.0, "NaN 回落默认");
        assert_eq!(rules.memory_pressure.recover, 100.0, "回差夹到 100");
        assert_eq!(rules.network_down.threshold, 1.0, "布尔阈值夹到 1");
        assert_eq!(rules.network_down.recover, 1.0, "布尔回差夹到 1");
        assert_eq!(rules.smart_status.threshold, 0.0, "低于下限夹到 0");
        assert_eq!(rules.smart_status.recover, 0.0);
        assert_eq!(rules.cooldown, MAX_COOLDOWN_MS);
    }
}
