//! 菜单栏 17 项指标：id 白名单、配置与标题排版。

use serde::{Deserialize, Deserializer, Serialize};

use crate::metrics::MetricsSnapshot;
use crate::units;

/// 拿不到数据时的统一占位（不隐藏整项、不塞假 0）。
pub const MISSING: &str = "—";

/// 菜单栏指标 id；顺序即默认展示顺序，也是白名单的唯一来源。
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MetricId {
    #[serde(rename = "downlink")]
    Downlink,
    #[serde(rename = "uplink")]
    Uplink,
    #[serde(rename = "todayTotal")]
    TodayTotal,
    #[serde(rename = "weekTotal")]
    WeekTotal,
    #[serde(rename = "cpu")]
    Cpu,
    #[serde(rename = "gpu")]
    Gpu,
    #[serde(rename = "memory")]
    Memory,
    #[serde(rename = "pressure")]
    Pressure,
    #[serde(rename = "disk")]
    Disk,
    #[serde(rename = "temp")]
    Temp,
    #[serde(rename = "power")]
    Power,
    #[serde(rename = "wifi")]
    Wifi,
    #[serde(rename = "battery")]
    Battery,
    #[serde(rename = "load")]
    Load,
    #[serde(rename = "tokenToday")]
    TokenToday,
    #[serde(rename = "token7d")]
    Token7d,
    #[serde(rename = "cacheHitRate")]
    CacheHitRate,
}

impl MetricId {
    pub const ALL: [MetricId; 17] = [
        MetricId::Downlink,
        MetricId::Uplink,
        MetricId::TodayTotal,
        MetricId::WeekTotal,
        MetricId::Cpu,
        MetricId::Gpu,
        MetricId::Memory,
        MetricId::Pressure,
        MetricId::Disk,
        MetricId::Temp,
        MetricId::Power,
        MetricId::Wifi,
        MetricId::Battery,
        MetricId::Load,
        MetricId::TokenToday,
        MetricId::Token7d,
        MetricId::CacheHitRate,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            MetricId::Downlink => "downlink",
            MetricId::Uplink => "uplink",
            MetricId::TodayTotal => "todayTotal",
            MetricId::WeekTotal => "weekTotal",
            MetricId::Cpu => "cpu",
            MetricId::Gpu => "gpu",
            MetricId::Memory => "memory",
            MetricId::Pressure => "pressure",
            MetricId::Disk => "disk",
            MetricId::Temp => "temp",
            MetricId::Power => "power",
            MetricId::Wifi => "wifi",
            MetricId::Battery => "battery",
            MetricId::Load => "load",
            MetricId::TokenToday => "tokenToday",
            MetricId::Token7d => "token7d",
            MetricId::CacheHitRate => "cacheHitRate",
        }
    }

    pub fn parse(id: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|m| m.as_str() == id)
    }
}

/// 白名单解析：保留已知 id、按输入顺序去重，未知 id 直接丢弃。
pub fn parse_enabled(raw: &[String]) -> Vec<MetricId> {
    let mut out: Vec<MetricId> = Vec::new();
    for item in raw {
        if let Some(id) = MetricId::parse(item) {
            if !out.contains(&id) {
                out.push(id);
            }
        }
    }
    out
}

fn default_enabled() -> Vec<MetricId> {
    vec![MetricId::Downlink, MetricId::Uplink]
}

fn default_true() -> bool {
    true
}

fn deserialize_enabled<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<MetricId>, D::Error> {
    let raw = Vec::<String>::deserialize(d).unwrap_or_default();
    Ok(parse_enabled(&raw))
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MenubarConfig {
    /// 勾选的指标，顺序即展示顺序
    #[serde(default = "default_enabled", deserialize_with = "deserialize_enabled")]
    pub enabled: Vec<MetricId>,
    /// 单位紧凑（K/M/G）还是全称（KB/MB/GB）
    #[serde(default = "default_true")]
    pub unit_compact: bool,
}

impl Default for MenubarConfig {
    fn default() -> Self {
        Self {
            enabled: default_enabled(),
            unit_compact: true,
        }
    }
}

/// 单项指标的显示文本；数据缺失返回 `—`。
pub fn format_metric(id: MetricId, snap: &MetricsSnapshot, unit_compact: bool) -> String {
    let network = snap.network.as_ref();
    match id {
        MetricId::Downlink => rate_text("↓", network.map(|n| n.rx_rate), unit_compact),
        MetricId::Uplink => rate_text("↑", network.map(|n| n.tx_rate), unit_compact),
        MetricId::TodayTotal => match network {
            Some(n) => format!(
                "Σ{}",
                units::format_bytes(n.today_rx.saturating_add(n.today_tx), unit_compact)
            ),
            None => MISSING.to_string(),
        },
        MetricId::Cpu => format!("CPU {}", units::format_percent(snap.cpu)),
        MetricId::Memory => format!("MEM {}", units::format_percent(snap.mem_ratio())),
        // M1 未采集的指标：整项保留，值显示占位。
        MetricId::WeekTotal
        | MetricId::Gpu
        | MetricId::Pressure
        | MetricId::Disk
        | MetricId::Temp
        | MetricId::Power
        | MetricId::Wifi
        | MetricId::Battery
        | MetricId::Load
        | MetricId::TokenToday
        | MetricId::Token7d
        | MetricId::CacheHitRate => MISSING.to_string(),
    }
}

fn rate_text(label: &str, rate: Option<f64>, unit_compact: bool) -> String {
    match rate {
        Some(bps) => format!(
            "{label}{}/s",
            units::format_bytes(bps.max(0.0).round() as u64, unit_compact)
        ),
        None => MISSING.to_string(),
    }
}

/// 按配置拼菜单栏标题；每项之间一个空格。全部取消勾选时为空串。
pub fn render_title(config: &MenubarConfig, snap: &MetricsSnapshot) -> String {
    config
        .enabled
        .iter()
        .map(|id| format_metric(*id, snap, config.unit_compact))
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::network::NetworkSnapshot;

    fn snapshot_with_network() -> MetricsSnapshot {
        MetricsSnapshot {
            cpu: 0.12,
            mem_used: 5_000,
            mem_total: 10_000,
            network: Some(NetworkSnapshot {
                rx_rate: 12_500.0,
                tx_rate: 800.0,
                today_rx: 1_200_000,
                today_tx: 300_000,
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    #[test]
    fn whitelist_keeps_known_and_dedupes() {
        let raw = [
            "uplink".to_string(),
            "cpu".to_string(),
            "nope".to_string(),
            "uplink".to_string(),
            "todayTotal".to_string(),
        ];
        assert_eq!(
            parse_enabled(&raw),
            vec![MetricId::Uplink, MetricId::Cpu, MetricId::TodayTotal]
        );
    }

    #[test]
    fn every_whitelisted_id_round_trips() {
        for id in MetricId::ALL {
            assert_eq!(MetricId::parse(id.as_str()), Some(id));
        }
        assert_eq!(MetricId::ALL.len(), 17);
    }

    #[test]
    fn unknown_ids_are_dropped_on_deserialize() {
        let text = r#"{"enabled":["cpu","bogus","wifi"],"unitCompact":false}"#;
        let config: MenubarConfig = serde_json::from_str(text).unwrap();
        assert_eq!(config.enabled, vec![MetricId::Cpu, MetricId::Wifi]);
        assert!(!config.unit_compact);
    }

    #[test]
    fn config_defaults_and_serializes_contract_shape() {
        let config = MenubarConfig::default();
        assert_eq!(config.enabled, vec![MetricId::Downlink, MetricId::Uplink]);
        assert!(config.unit_compact);
        let json = serde_json::to_string(&config).unwrap();
        assert_eq!(
            json,
            r#"{"enabled":["downlink","uplink"],"unitCompact":true}"#
        );
        assert_eq!(
            serde_json::from_str::<MenubarConfig>(&json).unwrap(),
            config
        );
        // 缺字段的旧配置回落到默认值
        let partial: MenubarConfig = serde_json::from_str(r#"{"enabled":["cpu"]}"#).unwrap();
        assert_eq!(partial.enabled, vec![MetricId::Cpu]);
        assert!(partial.unit_compact);
    }

    #[test]
    fn title_renders_values_and_placeholders() {
        let config = MenubarConfig {
            enabled: vec![MetricId::Downlink, MetricId::Uplink, MetricId::Load],
            unit_compact: true,
        };
        let title = render_title(&config, &snapshot_with_network());
        assert_eq!(title, format!("↓12.5 K/s ↑800 B/s {MISSING}"));

        let full = MenubarConfig {
            enabled: vec![MetricId::Downlink],
            unit_compact: false,
        };
        assert_eq!(render_title(&full, &snapshot_with_network()), "↓12.5 KB/s");

        let empty: MetricsSnapshot = MetricsSnapshot::default();
        assert_eq!(
            render_title(&config, &empty),
            format!("{MISSING} {MISSING} {MISSING}")
        );
    }
}
