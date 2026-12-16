//! 系统指标告警的阈值 / 持续时长 / 冷却期（`notify.systemAlertRules.*`，M13.5）。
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

/// 单条规则的数值设置。
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AlertThreshold {
    /// CPU / 内存 / 磁盘剩余用百分比，温度用摄氏度
    pub threshold: f64,
    /// 连续越线多久才触发（毫秒）
    pub sustain: u64,
}

impl Default for AlertThreshold {
    fn default() -> Self {
        Self {
            threshold: 90.0,
            sustain: 10_000,
        }
    }
}

impl AlertThreshold {
    const fn new(threshold: f64, sustain: u64) -> Self {
        Self { threshold, sustain }
    }

    fn normalize(&mut self, fallback: f64, min: f64, max: f64) {
        self.threshold = clamp_f64(self.threshold, min, max, fallback);
        self.sustain = self.sustain.min(MAX_SUSTAIN_MS);
    }
}

fn cpu() -> AlertThreshold {
    AlertThreshold::new(90.0, 10_000)
}

fn memory() -> AlertThreshold {
    AlertThreshold::new(90.0, 10_000)
}

fn disk_free() -> AlertThreshold {
    AlertThreshold::new(10.0, 10_000)
}

fn thermal() -> AlertThreshold {
    AlertThreshold::new(95.0, 10_000)
}

fn cooldown() -> u64 {
    300_000
}

/// 四条规则 + 全局冷却期；键名与 `docs/m13-alert/01-契约.md` 一一对应。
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
            cooldown: cooldown(),
        }
    }
}

impl SystemAlertRules {
    /// 设置 → 引擎规则（方向由指标决定，见 `AlertMetric::direction`）。
    pub fn rules(&self) -> Vec<AlertRule> {
        vec![
            AlertRule::new(
                AlertMetric::Cpu,
                self.cpu.threshold,
                self.cpu.sustain,
                self.cooldown,
            ),
            AlertRule::new(
                AlertMetric::Memory,
                self.memory.threshold,
                self.memory.sustain,
                self.cooldown,
            ),
            AlertRule::new(
                AlertMetric::DiskFree,
                self.disk_free.threshold,
                self.disk_free.sustain,
                self.cooldown,
            ),
            AlertRule::new(
                AlertMetric::Thermal,
                self.thermal.threshold,
                self.thermal.sustain,
                self.cooldown,
            ),
        ]
    }

    pub fn threshold(&self, metric: AlertMetric) -> AlertThreshold {
        match metric {
            AlertMetric::Cpu => self.cpu,
            AlertMetric::Memory => self.memory,
            AlertMetric::DiskFree => self.disk_free,
            AlertMetric::Thermal => self.thermal,
        }
    }
}

impl Normalize for SystemAlertRules {
    fn normalize(&mut self) {
        self.cpu.normalize(90.0, 10.0, 100.0);
        self.memory.normalize(90.0, 10.0, 100.0);
        // 磁盘看「剩余」，阈值 1–100%，1% 以下才有意义。
        self.disk_free.normalize(10.0, 1.0, 100.0);
        self.thermal.normalize(95.0, 30.0, 120.0);
        self.cooldown = self.cooldown.min(MAX_COOLDOWN_MS);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_contract() {
        let rules = SystemAlertRules::default();
        assert_eq!(rules.cpu.threshold, 90.0);
        assert_eq!(rules.memory.threshold, 90.0);
        assert_eq!(rules.disk_free.threshold, 10.0);
        assert_eq!(rules.thermal.threshold, 95.0);
        assert_eq!(rules.cpu.sustain, 10_000);
        assert_eq!(rules.cooldown, 300_000);
    }

    #[test]
    fn rules_carry_metric_direction_and_cooldown() {
        let rules = SystemAlertRules::default().rules();
        assert_eq!(rules.len(), 4);
        let cpu = rules.iter().find(|r| r.metric == AlertMetric::Cpu).unwrap();
        assert!(cpu.breached(90.0), "达到阈值即越线");
        let disk = rules
            .iter()
            .find(|r| r.metric == AlertMetric::DiskFree)
            .unwrap();
        assert!(disk.breached(9.9), "剩余低于阈值越线");
        assert!(!disk.breached(20.0));
        assert!(rules.iter().all(|rule| rule.cooldown_ms == 300_000));
    }

    #[test]
    fn partial_object_keeps_per_metric_defaults() {
        let parsed: SystemAlertRules =
            serde_json::from_str(r#"{ "cpu": { "threshold": 75 } }"#).unwrap();
        assert_eq!(parsed.cpu.threshold, 75.0);
        assert_eq!(parsed.cpu.sustain, 10_000, "缺 sustain 回落默认");
        assert_eq!(parsed.disk_free.threshold, 10.0, "磁盘不用 CPU 的默认值");
        assert_eq!(parsed.thermal.threshold, 95.0);
    }

    #[test]
    fn normalize_clamps_every_rule() {
        let mut rules = SystemAlertRules {
            cpu: AlertThreshold::new(300.0, 9_999_999),
            memory: AlertThreshold::new(f64::NAN, 10_000),
            disk_free: AlertThreshold::new(0.0, 10_000),
            thermal: AlertThreshold::new(-5.0, 10_000),
            cooldown: u64::MAX,
        };
        rules.normalize();
        assert_eq!(rules.cpu.threshold, 100.0);
        assert_eq!(rules.cpu.sustain, MAX_SUSTAIN_MS);
        assert_eq!(rules.memory.threshold, 90.0, "NaN 回落默认");
        assert_eq!(rules.disk_free.threshold, 1.0);
        assert_eq!(rules.thermal.threshold, 30.0);
        assert_eq!(rules.cooldown, MAX_COOLDOWN_MS);
    }
}
