//! 菜单栏 17 项指标：id 白名单、配置与标题排版。

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize};

use crate::metrics::MetricsSnapshot;
use crate::units;

/// 拿不到数据时的统一占位（不隐藏整项、不塞假 0）。
pub const MISSING: &str = "—";

/// 菜单栏密度档（M14.2）：紧凑单空格 / 舒适双空格 / 宽松 ` · ` 分隔符。
pub const DENSITIES: [&str; 3] = ["compact", "comfortable", "spacious"];
/// 单行 / 双行（均衡分两行）布局。
pub const LAYOUTS: [&str; 2] = ["singleLine", "twoLine"];
/// 快捷模板：default 按全部样式键（现状）；minimal 单行紧凑无标签；custom 显式走自定义前缀管线。
pub const TEMPLATES: [&str; 3] = ["default", "minimal", "custom"];
/// 标签档：full 现状 / compact 短标签 / hidden 只留数值。
pub const LABEL_STYLES: [&str; 3] = ["full", "compact", "hidden"];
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

/// 菜单栏渲染的全部样式输入：由桌面端从 v2 设置段映射，不改变 `MenubarConfig` 的序列化形状。
#[derive(Clone, Debug)]
pub struct RenderOptions<'a> {
    pub density: &'a str,
    pub layout: &'a str,
    pub template: &'a str,
    pub label_style: &'a str,
    pub custom_labels: &'a BTreeMap<String, String>,
    /// true 时把 CPU 追加进有效指标列表（已勾选则不重复）。
    pub shows_cpu: bool,
}

/// 有效指标列表：`metrics` 原顺序 + `showsCPU` 强制注入 CPU（仅当未勾选时追加到末尾）。
pub fn effective_enabled(config: &MenubarConfig, shows_cpu: bool) -> Vec<MetricId> {
    let mut ids = config.enabled.clone();
    if shows_cpu && !ids.contains(&MetricId::Cpu) {
        ids.push(MetricId::Cpu);
    }
    ids
}

/// 单项指标的显示文本；数据缺失返回 `—`。
pub fn format_metric(id: MetricId, snap: &MetricsSnapshot, unit_compact: bool) -> String {
    let empty = BTreeMap::new();
    format_metric_styled(id, snap, unit_compact, "full", &empty)
}

/// 按标签档 / 自定义前缀渲染单项。标签档非法回落 `full`；空/全空白自定义前缀回落内置标签。
/// `"custom"` 是模板专用的内部档：有自定义前缀则显示前缀，未填写只留数值。
pub fn format_metric_styled(
    id: MetricId,
    snap: &MetricsSnapshot,
    unit_compact: bool,
    label_style: &str,
    custom_labels: &BTreeMap<String, String>,
) -> String {
    let style = match label_style {
        "compact" => "compact",
        "hidden" => "hidden",
        "custom" => "custom",
        _ => "full",
    };
    let value = metric_value(id, snap, unit_compact);
    if style == "hidden" {
        return value;
    }
    let custom = custom_labels
        .get(id.as_str())
        .map(|text| text.trim())
        .filter(|text| !text.is_empty());
    if let Some(label) = custom {
        return format!("{label} {value}");
    }
    if style == "custom" {
        return value;
    }
    match builtin_label(id, style) {
        Some((label, true)) if value != MISSING => format!("{label} {value}"),
        Some((label, false)) if value != MISSING => format!("{label}{value}"),
        _ => value,
    }
}

/// 指标数值部分（不含标签）：网络带 `/s`，今日总量只给字节文本。
fn metric_value(id: MetricId, snap: &MetricsSnapshot, unit_compact: bool) -> String {
    let network = snap.network.as_ref();
    match id {
        MetricId::Downlink => rate_value(network.map(|n| n.rx_rate), unit_compact),
        MetricId::Uplink => rate_value(network.map(|n| n.tx_rate), unit_compact),
        MetricId::TodayTotal => match network {
            Some(n) => units::format_bytes(n.today_rx.saturating_add(n.today_tx), unit_compact),
            None => MISSING.to_string(),
        },
        MetricId::Cpu => units::format_percent(snap.cpu),
        MetricId::Memory => units::format_percent(snap.mem_ratio()),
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

fn rate_value(rate: Option<f64>, unit_compact: bool) -> String {
    match rate {
        Some(bps) => format!(
            "{}/s",
            units::format_bytes(bps.max(0.0).round() as u64, unit_compact)
        ),
        None => MISSING.to_string(),
    }
}

/// 内置标签（full / compact）；返回 `(标签, 是否与数值间留空格)`。隐藏档不调用。
fn builtin_label(id: MetricId, label_style: &str) -> Option<(&'static str, bool)> {
    let compact = label_style == "compact";
    match id {
        MetricId::Downlink => Some(("↓", false)),
        MetricId::Uplink => Some(("↑", false)),
        MetricId::TodayTotal => Some(("Σ", false)),
        MetricId::Cpu => Some((if compact { "C" } else { "CPU" }, true)),
        MetricId::Memory => Some((if compact { "M" } else { "MEM" }, true)),
        _ => None,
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
    let empty = BTreeMap::new();
    let options = RenderOptions {
        density,
        layout,
        template: "default",
        label_style: "full",
        custom_labels: &empty,
        shows_cpu: false,
    };
    render_title_with(config, &options, snap)
}

/// 全量渲染：消费 template / density / layout / labelStyle / customLabels / showsCPU。
/// `minimal` 强制单行紧凑且隐藏标签（忽略四个样式键）；`custom` 保留密度/布局，只显示有自定义
/// 前缀的标签、未填写只留数值（忽略 labelStyle）；`default` 全部样式键生效（现状）。
/// 未知 template 回落 `default`，未知 labelStyle 回落 `full`，未知 density/layout 沿用既有回落。
pub fn render_title_with(
    config: &MenubarConfig,
    options: &RenderOptions,
    snap: &MetricsSnapshot,
) -> String {
    let template = match options.template {
        "minimal" => "minimal",
        "custom" => "custom",
        _ => "default",
    };
    let empty = BTreeMap::new();
    let (density, layout, label_style, custom_labels) = match template {
        // 极简：无视全部样式键，固定单行紧凑无标签。
        "minimal" => ("compact", "singleLine", "hidden", &empty),
        // 自定义：只显示有自定义前缀的标签，未填写的指标只留数值（标签档不参与）。
        "custom" => (
            options.density,
            options.layout,
            "custom",
            options.custom_labels,
        ),
        // 默认：密度 / 布局 / 标签档 / 自定义前缀全部生效（现状）。
        _ => (
            options.density,
            options.layout,
            options.label_style,
            options.custom_labels,
        ),
    };
    let parts: Vec<String> = effective_enabled(config, options.shows_cpu)
        .iter()
        .map(|id| format_metric_styled(*id, snap, config.unit_compact, label_style, custom_labels))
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
    sparkline_metric_with(config, false)
}

/// 与标题同一份有效指标列表（含 `showsCPU` 强制注入的 CPU）选火花线指标。
pub fn sparkline_metric_with(config: &MenubarConfig, shows_cpu: bool) -> Option<MetricId> {
    let enabled = effective_enabled(config, shows_cpu);
    [MetricId::Cpu, MetricId::Memory, MetricId::Downlink]
        .into_iter()
        .find(|id| enabled.contains(id))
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

    fn config_with(ids: &[MetricId]) -> MenubarConfig {
        MenubarConfig {
            enabled: ids.to_vec(),
            unit_compact: true,
        }
    }

    fn base_options<'a>(custom_labels: &'a BTreeMap<String, String>) -> RenderOptions<'a> {
        RenderOptions {
            density: "compact",
            layout: "singleLine",
            template: "default",
            label_style: "full",
            custom_labels,
            shows_cpu: false,
        }
    }

    #[test]
    fn default_render_options_match_the_existing_styled_renderer() {
        let snap = snapshot_with_network();
        let config = config_with(&[MetricId::Downlink, MetricId::Uplink, MetricId::Cpu]);
        let empty = BTreeMap::new();
        let options = base_options(&empty);
        assert_eq!(
            render_title_with(&config, &options, &snap),
            render_title_styled(&config, "compact", "singleLine", &snap)
        );
        // 旧入口的 format_metric 仍等于 full 档、无自定义前缀
        assert_eq!(
            format_metric(MetricId::Cpu, &snap, true),
            format_metric_styled(MetricId::Cpu, &snap, true, "full", &empty)
        );
    }

    #[test]
    fn label_styles_full_compact_hidden_and_unknown_fallback() {
        let snap = snapshot_with_network();
        let config = config_with(&[MetricId::Downlink, MetricId::Cpu, MetricId::Memory]);
        let empty = BTreeMap::new();
        let render = |style: &str| {
            let mut options = base_options(&empty);
            options.label_style = style;
            render_title_with(&config, &options, &snap)
        };
        let full = render("full");
        assert_eq!(full, "↓12.5 K/s CPU 12% MEM 50%");
        assert_eq!(render("compact"), "↓12.5 K/s C 12% M 50%");
        assert_eq!(render("hidden"), "12.5 K/s 12% 50%");
        // 未知档回落 full，不吞项
        assert_eq!(render("tiny"), full);
        // 隐藏档：今日总量去 Σ、缺失仍为 —
        let totals = config_with(&[MetricId::TodayTotal, MetricId::Load]);
        let mut hidden = base_options(&empty);
        hidden.label_style = "hidden";
        assert_eq!(render_title_with(&totals, &hidden, &snap), "1.50 M —");
    }

    #[test]
    fn custom_labels_override_prefix_and_blank_falls_back() {
        let snap = snapshot_with_network();
        let config = config_with(&[
            MetricId::Downlink,
            MetricId::Cpu,
            MetricId::Memory,
            MetricId::Load,
        ]);
        let mut custom = BTreeMap::new();
        custom.insert("downlink".to_string(), "下载".to_string());
        custom.insert("cpu".to_string(), "处理器".to_string());
        custom.insert("memory".to_string(), "   ".to_string());
        custom.insert("load".to_string(), "负载".to_string());
        let options = base_options(&custom);
        assert_eq!(
            render_title_with(&config, &options, &snap),
            "下载 12.5 K/s 处理器 12% MEM 50% 负载 —"
        );
        // 短标签档下自定义前缀同样覆盖；空白项回落内置短标签
        let mut compact = base_options(&custom);
        compact.label_style = "compact";
        assert_eq!(
            render_title_with(&config, &compact, &snap),
            "下载 12.5 K/s 处理器 12% M 50% 负载 —"
        );
        // hidden 优先：只留数值，不显示自定义前缀
        let mut hidden = base_options(&custom);
        hidden.label_style = "hidden";
        assert_eq!(
            render_title_with(&config, &hidden, &snap),
            "12.5 K/s 12% 50% —"
        );
    }

    #[test]
    fn templates_default_minimal_custom_and_unknown_fallback() {
        let snap = snapshot_with_network();
        let config = config_with(&[MetricId::Downlink, MetricId::Cpu, MetricId::Memory]);
        let mut custom = BTreeMap::new();
        custom.insert("cpu".to_string(), "芯片".to_string());
        let mut base = base_options(&custom);
        base.density = "spacious";
        base.layout = "twoLine";
        let default = render_title_with(&config, &base, &snap);
        assert_eq!(default, "↓12.5 K/s · 芯片 12%\nMEM 50%");
        // custom：保留密度/布局；有自定义前缀的显示前缀，未填的只留数值
        let custom_template = RenderOptions {
            template: "custom",
            ..base
        };
        let custom_title = render_title_with(&config, &custom_template, &snap);
        assert_eq!(custom_title, "12.5 K/s · 芯片 12%\n50%");
        assert_ne!(custom_title, default);
        // minimal：单行、1 空格、无标签，忽略密度/布局/标签档/自定义前缀
        let minimal = RenderOptions {
            template: "minimal",
            ..base
        };
        let minimal_title = render_title_with(&config, &minimal, &snap);
        assert_eq!(minimal_title, "12.5 K/s 12% 50%");
        assert_ne!(minimal_title, default);
        assert_ne!(minimal_title, custom_title);
        // 未知模板回落 default
        let bogus = RenderOptions {
            template: "fancy",
            ..base
        };
        assert_eq!(render_title_with(&config, &bogus, &snap), default);
    }

    #[test]
    fn shows_cpu_forces_cpu_without_duplicating() {
        let snap = snapshot_with_network();
        let config = config_with(&[MetricId::Downlink, MetricId::Uplink]);
        let empty = BTreeMap::new();
        let mut options = base_options(&empty);
        assert_eq!(
            render_title_with(&config, &options, &snap),
            "↓12.5 K/s ↑800 B/s"
        );
        options.shows_cpu = true;
        assert_eq!(
            effective_enabled(&config, true),
            vec![MetricId::Downlink, MetricId::Uplink, MetricId::Cpu]
        );
        assert_eq!(
            render_title_with(&config, &options, &snap),
            "↓12.5 K/s ↑800 B/s CPU 12%"
        );
        // 已勾选 CPU：保持原位、不重复
        let with_cpu = config_with(&[MetricId::Cpu, MetricId::Downlink]);
        assert_eq!(
            effective_enabled(&with_cpu, true),
            vec![MetricId::Cpu, MetricId::Downlink]
        );
        assert_eq!(
            render_title_with(&with_cpu, &options, &snap),
            "CPU 12% ↓12.5 K/s"
        );
        // 关闭时不删用户勾选的 CPU
        options.shows_cpu = false;
        assert_eq!(
            render_title_with(&with_cpu, &options, &snap),
            "CPU 12% ↓12.5 K/s"
        );
        // minimal 同样包含强制注入的 CPU；sparkline 使用同一有效列表
        let mut minimal = base_options(&empty);
        minimal.template = "minimal";
        minimal.shows_cpu = true;
        assert_eq!(
            render_title_with(&config, &minimal, &snap),
            "12.5 K/s 800 B/s 12%"
        );
        assert_eq!(sparkline_metric_with(&config, true), Some(MetricId::Cpu));
        assert_eq!(
            sparkline_metric_with(&config, false),
            Some(MetricId::Downlink)
        );
    }
}
