//! 菜单栏 17 项指标：id 白名单、配置与标题排版。

use serde::{Deserialize, Deserializer, Serialize};

use crate::metrics::MetricsSnapshot;
use crate::units;

/// 拿不到数据时的统一占位（不隐藏整项、不塞假 0）。
pub const MISSING: &str = "—";

/// 菜单栏密度档（M14.2）：紧凑单空格 / 舒适双空格 / 宽松 ` · ` 分隔符。
pub const DENSITIES: [&str; 3] = ["compact", "comfortable", "spacious"];
/// 单行 / 双行（均衡分两行）布局。
pub const LAYOUTS: [&str; 2] = ["singleLine", "twoLine"];
/// 标题里内嵌趋势用的采样点数；与托盘 sparkline 同宽。
pub const HISTORY_LEN: usize = 24;
/// 托盘图标里的火花线像素尺寸（1× 点，与 Tauri Image 同单位）。
pub const SPARKLINE_WIDTH: u32 = 24;
pub const SPARKLINE_HEIGHT: u32 = 18;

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

fn density_gap(density: &str) -> &'static str {
    match density {
        "comfortable" => "  ",
        "spacious" => " · ",
        _ => " ",
    }
}

fn layout_two_line(layout: &str) -> bool {
    layout == "twoLine"
}

/// 按配置拼单行菜单栏标题（紧凑密度、单行布局）；等价于 `render_title_styled(..., "compact", "singleLine", ...)`。
pub fn render_title(config: &MenubarConfig, snap: &MetricsSnapshot) -> String {
    render_title_styled(config, "compact", "singleLine", snap)
}

/// 按密度 / 布局拼菜单栏标题；密度决定项间分隔（紧凑 1 空格 / 舒适 2 空格 / 宽松 ` · `），
/// `twoLine` 把勾选项均衡拆成两行。全部取消勾选时为空串。
pub fn render_title_styled(
    config: &MenubarConfig,
    density: &str,
    layout: &str,
    snap: &MetricsSnapshot,
) -> String {
    let parts: Vec<String> = config
        .enabled
        .iter()
        .map(|id| format_metric(*id, snap, config.unit_compact))
        .collect();
    if parts.is_empty() {
        return String::new();
    }
    let gap = density_gap(density);
    if layout_two_line(layout) && parts.len() > 1 {
        // 第一行多拿一个（3 项 → 2 + 1），保证下行不空。
        let split = parts.len().div_ceil(2);
        format!("{}\n{}", parts[..split].join(gap), parts[split..].join(gap))
    } else {
        parts.join(gap)
    }
}

/// 内嵌火花线选哪个指标：优先 CPU → 内存 → 下载速率；都没勾选或没有历史时不显示。
pub fn sparkline_metric(config: &MenubarConfig) -> Option<MetricId> {
    [MetricId::Cpu, MetricId::Memory, MetricId::Downlink]
        .into_iter()
        .find(|id| config.enabled.contains(id))
}

/// 生成 `width × height` 的白字 RGBA 火花线（模板图只用 alpha，RGB 固定 255）。
/// 空样本返回全透明图；常数序列画中线；不足 2 点也可画单点。
pub fn sparkline_rgba(samples: &[f32], width: u32, height: u32) -> Vec<u8> {
    let mut out = vec![0u8; width as usize * height as usize * 4];
    if samples.is_empty() || width == 0 || height == 0 {
        return out;
    }
    let values: Vec<f32> = samples
        .iter()
        .copied()
        .filter(|value| value.is_finite())
        .collect();
    if values.is_empty() {
        return out;
    }
    let lo = values.iter().copied().fold(f32::INFINITY, f32::min);
    let hi = values.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let range = hi - lo;
    let n = values.len();
    let mut previous: Option<u32> = None;
    for x in 0..width {
        let t = if width > 1 {
            x as f32 / (width - 1) as f32
        } else {
            0.0
        };
        let pos = t * (n - 1) as f32;
        let index = pos.floor() as usize;
        let next = (index + 1).min(n - 1);
        let value = values[index] + (values[next] - values[index]) * (pos - index as f32);
        let normalized = if range > 1e-6 {
            ((value - lo) / range).clamp(0.0, 1.0)
        } else {
            0.5
        };
        let y = ((1.0 - normalized) * (height - 1) as f32).round() as u32;
        let top = previous.map_or(y, |prev| prev.min(y));
        let bottom = previous.map_or(y, |prev| prev.max(y));
        for yy in top..=bottom.min(height - 1) {
            let offset = ((yy * width + x) * 4) as usize;
            out[offset] = 255;
            out[offset + 1] = 255;
            out[offset + 2] = 255;
            out[offset + 3] = 255;
        }
        previous = Some(y);
    }
    out
}

/// 把原托盘图标（缩到火花线同高）与火花线拼成一张模板图：原图标 + gap + 火花线。
/// 原图尺寸不合法时退化为只有火花线；返回 `(rgba, width, height)`。
pub fn compose_sparkline_icon(
    base_rgba: &[u8],
    base_w: u32,
    base_h: u32,
    samples: &[f32],
    spark_w: u32,
    spark_h: u32,
    gap: u32,
) -> (Vec<u8>, u32, u32) {
    let spark = sparkline_rgba(samples, spark_w, spark_h);
    let valid_base =
        base_w > 0 && base_h > 0 && base_rgba.len() >= (base_w as usize * base_h as usize * 4);
    if !valid_base {
        return (spark, spark_w, spark_h);
    }
    let base_out_h = spark_h.max(1);
    let base_out_w = ((base_w as f32 * base_out_h as f32 / base_h as f32).round() as u32).max(1);
    let total_w = base_out_w + gap + spark_w;
    let mut out = vec![0u8; total_w as usize * spark_h as usize * 4];
    for y in 0..spark_h {
        let sy = ((y as f64 + 0.5) * base_h as f64 / spark_h as f64) as u32;
        let sy = sy.min(base_h - 1);
        for x in 0..base_out_w {
            let sx = ((x as f64 + 0.5) * base_w as f64 / base_out_w as f64) as u32;
            let sx = sx.min(base_w - 1);
            let src = ((sy * base_w + sx) * 4) as usize;
            let dst = ((y * total_w + x) * 4) as usize;
            out[dst..dst + 4].copy_from_slice(&base_rgba[src..src + 4]);
        }
    }
    for y in 0..spark_h {
        for x in 0..spark_w {
            let src = ((y * spark_w + x) * 4) as usize;
            let dst = ((y * total_w + base_out_w + gap + x) * 4) as usize;
            out[dst..dst + 4].copy_from_slice(&spark[src..src + 4]);
        }
    }
    (out, total_w, spark_h)
}

/// 趋势方向：首尾相对变化在 ±5% 内算平稳。空 / 单点也算平稳。
pub fn trend_arrow(samples: &[f32]) -> &'static str {
    let values: Vec<f32> = samples
        .iter()
        .copied()
        .filter(|value| value.is_finite())
        .collect();
    let (Some(first), Some(last)) = (values.first(), values.last()) else {
        return "→";
    };
    let scale = first.abs().max(last.abs()).max(1e-6);
    if (last - first).abs() <= scale * 0.05 {
        "→"
    } else if last > first {
        "↑"
    } else {
        "↓"
    }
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

    #[test]
    fn three_density_tiers_render_distinct_titles() {
        let snap = snapshot_with_network();
        let with_density = |density: &str| {
            let config = MenubarConfig {
                enabled: vec![MetricId::Downlink, MetricId::Uplink],
                ..MenubarConfig::default()
            };
            render_title_styled(&config, density, "singleLine", &snap)
        };
        let compact = with_density("compact");
        let comfortable = with_density("comfortable");
        let spacious = with_density("spacious");
        assert_eq!(compact, "↓12.5 K/s ↑800 B/s");
        assert_eq!(comfortable, "↓12.5 K/s  ↑800 B/s");
        assert_eq!(spacious, "↓12.5 K/s · ↑800 B/s");
        assert_ne!(compact, comfortable);
        assert_ne!(comfortable, spacious);
        assert_ne!(compact, spacious);
        // 未知档按紧凑排版，不吞项
        assert_eq!(with_density("fancy"), compact);
    }

    #[test]
    fn two_line_layout_splits_balanced_and_differs_from_single_line() {
        let snap = snapshot_with_network();
        let config = MenubarConfig {
            enabled: vec![
                MetricId::Downlink,
                MetricId::Uplink,
                MetricId::Cpu,
                MetricId::Memory,
            ],
            ..MenubarConfig::default()
        };
        let single = render_title_styled(&config, "compact", "singleLine", &snap);
        let two = render_title_styled(&config, "compact", "twoLine", &snap);
        assert_eq!(single, "↓12.5 K/s ↑800 B/s CPU 12% MEM 50%");
        assert_eq!(two, "↓12.5 K/s ↑800 B/s\nCPU 12% MEM 50%");
        assert_ne!(single, two);

        // 3 项 → 上 2 下 1；双行 + 宽松分隔符同时生效
        let odd = MenubarConfig {
            enabled: vec![MetricId::Cpu, MetricId::Memory, MetricId::Downlink],
            ..MenubarConfig::default()
        };
        assert_eq!(
            render_title_styled(&odd, "spacious", "twoLine", &snap),
            "CPU 12% · MEM 50%\n↓12.5 K/s"
        );
        // 1 项不产生空行；未知布局按单行
        let one = MenubarConfig {
            enabled: vec![MetricId::Cpu],
            ..MenubarConfig::default()
        };
        assert_eq!(
            render_title_styled(&one, "compact", "twoLine", &snap),
            "CPU 12%"
        );
        assert_eq!(
            render_title_styled(&config, "compact", "grid", &snap),
            single
        );
    }

    #[test]
    fn sparkline_metric_prefers_cpu_then_memory_then_downlink() {
        let config = |ids: &[MetricId]| MenubarConfig {
            enabled: ids.to_vec(),
            ..MenubarConfig::default()
        };
        assert_eq!(
            sparkline_metric(&config(&[MetricId::Downlink, MetricId::Cpu])),
            Some(MetricId::Cpu)
        );
        assert_eq!(
            sparkline_metric(&config(&[MetricId::Downlink, MetricId::Memory])),
            Some(MetricId::Memory)
        );
        assert_eq!(
            sparkline_metric(&config(&[MetricId::TokenToday, MetricId::Downlink])),
            Some(MetricId::Downlink)
        );
        assert_eq!(
            sparkline_metric(&config(&[MetricId::Load, MetricId::TokenToday])),
            None
        );
    }

    #[test]
    fn sparkline_rgba_is_transparent_for_empty_and_distinguishes_direction() {
        let (w, h) = (24u32, 18u32);
        let empty = sparkline_rgba(&[], w, h);
        assert_eq!(empty.len(), 24 * 18 * 4);
        assert!(empty.iter().all(|byte| *byte == 0));

        let rising: Vec<f32> = (0..24).map(|value| value as f32).collect();
        let falling: Vec<f32> = rising.iter().rev().copied().collect();
        let up = sparkline_rgba(&rising, w, h);
        let down = sparkline_rgba(&falling, w, h);
        assert_eq!(up.len(), 24 * 18 * 4);
        let painted = up.chunks_exact(4).filter(|px| px[3] > 0).count();
        assert!(painted > 24, "至少每个 x 列画一笔，实际 {painted}");
        assert_ne!(up, down, "上升与下降的火花线必须不同");
        assert!(up
            .chunks_exact(4)
            .filter(|px| px[3] > 0)
            .all(|px| px[0] == 255 && px[1] == 255 && px[2] == 255));
        // 常数序列画中线（不是空图）
        let flat = sparkline_rgba(&[0.5; 24], w, h);
        assert!(flat.chunks_exact(4).any(|px| px[3] > 0));
    }

    #[test]
    fn compose_icon_keeps_logo_and_appends_sparkline() {
        let base = vec![255u8; 36 * 36 * 4];
        let samples: Vec<f32> = (0..24).map(|value| value as f32).collect();
        let (rgba, width, height) = compose_sparkline_icon(&base, 36, 36, &samples, 24, 18, 2);
        assert_eq!(width, 18 + 2 + 24);
        assert_eq!(height, 18);
        assert_eq!(rgba.len(), width as usize * height as usize * 4);
        let alpha_at = |x: u32, y: u32| rgba[((y * width + x) * 4 + 3) as usize];
        assert!(alpha_at(0, 0) > 0, "左侧保留原图标");
        let painted_spark = (0..height)
            .flat_map(|y| (20..width).map(move |x| (x, y)))
            .filter(|(x, y)| alpha_at(*x, *y) > 0)
            .count();
        assert!(painted_spark > 0, "右侧有火花线");
        // 非法底图退化为纯火花线
        let (only, w, h) = compose_sparkline_icon(&[], 0, 0, &samples, 24, 18, 2);
        assert_eq!((w, h), (24, 18));
        assert_eq!(only.len(), 24 * 18 * 4);
    }

    #[test]
    fn trend_arrow_reports_direction_with_deadband() {
        assert_eq!(trend_arrow(&[]), "→");
        assert_eq!(trend_arrow(&[0.5]), "→");
        assert_eq!(trend_arrow(&[0.1, 0.2, 0.6]), "↑");
        assert_eq!(trend_arrow(&[0.6, 0.2, 0.1]), "↓");
        assert_eq!(trend_arrow(&[100.0, 101.0]), "→");
        assert_eq!(trend_arrow(&[0.0, 10.0]), "↑");
    }
}
