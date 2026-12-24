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
/// 每指标模板的长度上限（Unicode 字符数）；超长的模板在归一化时整条丢弃（不截断）。
pub const METRIC_TEMPLATE_MAX_CHARS: usize = 64;
/// 旧版 sparkline 自动选择值；加载归一化时映射为 [`SPARKLINE_NONE`]（不再自动叠加）。
pub const SPARKLINE_AUTO: &str = "auto";
/// sparkline 指标选择：不叠加火花线（默认）。
pub const SPARKLINE_NONE: &str = "none";
/// sparkline 指标选择的全部合法值：`none` + 17 指标（顺序同 `MetricId::ALL`）。
pub const SPARKLINE_SELECTIONS: [&str; 18] = [
    "none",
    "downlink",
    "uplink",
    "todayTotal",
    "weekTotal",
    "cpu",
    "gpu",
    "memory",
    "pressure",
    "disk",
    "temp",
    "power",
    "wifi",
    "battery",
    "load",
    "tokenToday",
    "token7d",
    "cacheHitRate",
];

/// 菜单栏指标 id；顺序即默认展示顺序，也是白名单的唯一来源。
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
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
    /// 每指标模板：metricId -> 白名单占位符模板串；空 map = 全部回退全局模板。
    pub metric_templates: &'a BTreeMap<String, String>,
    /// sparkline 指标选择：`auto` 或 17 指标 id 之一。
    pub sparkline_metric: &'a str,
    /// true 时把 CPU 追加进有效指标列表（已勾选则不重复）。
    pub shows_cpu: bool,
}

/// Token 三项指标的渲染输入；`None` = 尚未取到（渲染为 `—`，不塞假 0）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MenubarToken {
    /// 今日区间 `totals.usage.total()`。
    pub today: Option<u64>,
    /// 近 7 天区间 `totals.usage.total()`。
    pub week: Option<u64>,
    /// 今日缓存命中率，0..=1；非有限或越界视为缺失。
    pub cache_hit_rate: Option<f32>,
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
    format_metric_with_token(id, snap, unit_compact, None)
}

/// 带 Token 数据的单项指标显示文本；`token = None` 等价于旧入口。
pub fn format_metric_with_token(
    id: MetricId,
    snap: &MetricsSnapshot,
    unit_compact: bool,
    token: Option<&MenubarToken>,
) -> String {
    let empty = BTreeMap::new();
    format_metric_styled_with_token(id, snap, unit_compact, "full", &empty, token)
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
    format_metric_styled_with_token(id, snap, unit_compact, label_style, custom_labels, None)
}

/// 按标签档 / 自定义前缀 + Token 数据渲染单项；口径同 [`format_metric_styled`]。
pub fn format_metric_styled_with_token(
    id: MetricId,
    snap: &MetricsSnapshot,
    unit_compact: bool,
    label_style: &str,
    custom_labels: &BTreeMap<String, String>,
    token: Option<&MenubarToken>,
) -> String {
    let style = match label_style {
        "compact" => "compact",
        "hidden" => "hidden",
        "custom" => "custom",
        _ => "full",
    };
    let value = metric_value(id, snap, unit_compact, token);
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
fn metric_value(
    id: MetricId,
    snap: &MetricsSnapshot,
    unit_compact: bool,
    token: Option<&MenubarToken>,
) -> String {
    let parts = metric_parts(id, snap, unit_compact, token);
    format!("{}{}", parts.value, parts.unit)
}

/// 单项指标的数值与单位两段（模板占位符 `{value}` / `{unit}` 的来源）；缺失为 `—` + 空串。
#[derive(Clone, Debug, PartialEq)]
pub struct MetricParts {
    pub value: String,
    pub unit: String,
}

fn missing_parts() -> MetricParts {
    MetricParts {
        value: MISSING.to_string(),
        unit: String::new(),
    }
}

/// `"12.5 K"` → (`"12.5"`, `" K"`)：保留单位前导空格，拼回去逐字节等于原格式化输出。
fn split_bytes_unit(text: &str) -> MetricParts {
    match text.rsplit_once(' ') {
        Some((value, unit)) => MetricParts {
            value: value.to_string(),
            unit: format!(" {unit}"),
        },
        None => MetricParts {
            value: text.to_string(),
            unit: String::new(),
        },
    }
}

fn percent_parts(ratio: f32) -> MetricParts {
    let text = units::format_percent(ratio);
    match text.strip_suffix('%') {
        Some(value) => MetricParts {
            value: value.to_string(),
            unit: "%".to_string(),
        },
        None => MetricParts {
            value: text,
            unit: String::new(),
        },
    }
}

fn rate_parts(rate: Option<f64>, unit_compact: bool) -> MetricParts {
    match rate {
        Some(bps) => {
            let bytes = bps.max(0.0).round() as u64;
            let parts = split_bytes_unit(&units::format_bytes(bytes, unit_compact));
            MetricParts {
                unit: format!("{}/s", parts.unit),
                ..parts
            }
        }
        None => missing_parts(),
    }
}

/// Token 量级：1000 进制 K/M/B；<1000 整数，≥1000 保留 1 位小数（如 `1.2 M`）。
/// Token 没有字节的全称单位（KB/MB），`unit_compact` 短/完整两档统一用 K/M/B。
fn token_count_parts(count: Option<u64>, _unit_compact: bool) -> MetricParts {
    let Some(count) = count else {
        return missing_parts();
    };
    if count < 1000 {
        return MetricParts {
            value: count.to_string(),
            unit: String::new(),
        };
    }
    let units = ["", "K", "M", "B"];
    let mut value = count as f64;
    let mut unit = 0;
    // 999_950 四舍五入到 1 位小数会变成 1000.0 K，提前进位到下一档。
    while value >= 999.95 && unit < units.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    MetricParts {
        value: format!("{value:.1}"),
        unit: format!(" {}", units[unit]),
    }
}

fn cache_hit_parts(rate: Option<f32>) -> MetricParts {
    match rate.filter(|value| value.is_finite()) {
        Some(rate) => percent_parts(rate.clamp(0.0, 1.0)),
        None => missing_parts(),
    }
}

fn metric_parts(
    id: MetricId,
    snap: &MetricsSnapshot,
    unit_compact: bool,
    token: Option<&MenubarToken>,
) -> MetricParts {
    let network = snap.network.as_ref();
    match id {
        MetricId::Downlink => rate_parts(network.map(|n| n.rx_rate), unit_compact),
        MetricId::Uplink => rate_parts(network.map(|n| n.tx_rate), unit_compact),
        MetricId::TodayTotal => match network {
            Some(n) => split_bytes_unit(&units::format_bytes(
                n.today_rx.saturating_add(n.today_tx),
                unit_compact,
            )),
            None => missing_parts(),
        },
        MetricId::Cpu => percent_parts(snap.cpu),
        MetricId::Memory => percent_parts(snap.mem_ratio()),
        MetricId::TokenToday => token_count_parts(token.and_then(|t| t.today), unit_compact),
        MetricId::Token7d => token_count_parts(token.and_then(|t| t.week), unit_compact),
        MetricId::CacheHitRate => cache_hit_parts(token.and_then(|t| t.cache_hit_rate)),
        // M1 未采集的指标：整项保留，值显示占位。
        MetricId::WeekTotal
        | MetricId::Gpu
        | MetricId::Pressure
        | MetricId::Disk
        | MetricId::Temp
        | MetricId::Power
        | MetricId::Wifi
        | MetricId::Battery
        | MetricId::Load => missing_parts(),
    }
}

/// 单条模板归一化：trim 后非空且 ≤64 个 Unicode 字符才保留；空白 / 超长返回 `None`（回退全局模板）。
pub fn normalize_template(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().count() > METRIC_TEMPLATE_MAX_CHARS {
        return None;
    }
    Some(trimmed.to_string())
}

/// 每指标模板 map 归一化：丢弃未知指标 key / 空白 / 超长；key 规范为 `MetricId::as_str()`。
pub fn normalize_metric_templates(raw: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    raw.iter()
        .filter_map(|(key, value)| {
            let id = MetricId::parse(key.trim())?;
            let template = normalize_template(value)?;
            Some((id.as_str().to_string(), template))
        })
        .collect()
}

/// 模板替换：只认 `{label}` / `{labelShort}` / `{value}` / `{unit}` 四个白名单占位符；
/// 其它 `{...}` 与未闭合的 `{` 原样保留，替换结果不再递归扫描。
pub fn render_metric_template(
    template: &str,
    label: &str,
    label_short: &str,
    value: &str,
    unit: &str,
) -> String {
    let mut out = String::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else {
            out.push_str(&rest[open..]);
            return out;
        };
        let name = &after[..close];
        match name {
            "label" => out.push_str(label),
            "labelShort" => out.push_str(label_short),
            "value" => out.push_str(value),
            "unit" => out.push_str(unit),
            _ => {
                out.push('{');
                out.push_str(name);
                out.push('}');
            }
        }
        rest = &after[close + 1..];
    }
    out.push_str(rest);
    out
}

/// 有合法 per-metric 模板时按模板渲染单项；缺失数据固定 `—`（不套模板）。
/// `{label}` = customLabels 优先、否则内置 full 标签；`{labelShort}` = 内置 compact 标签。
fn format_metric_template(
    id: MetricId,
    snap: &MetricsSnapshot,
    unit_compact: bool,
    template: &str,
    custom_labels: &BTreeMap<String, String>,
    token: Option<&MenubarToken>,
) -> String {
    let parts = metric_parts(id, snap, unit_compact, token);
    if parts.value == MISSING {
        return MISSING.to_string();
    }
    let custom = custom_labels
        .get(id.as_str())
        .map(|text| text.trim())
        .filter(|text| !text.is_empty());
    let label = custom
        .or_else(|| builtin_label(id, "full").map(|(label, _)| label))
        .unwrap_or("");
    let label_short = builtin_label(id, "compact")
        .map(|(label, _)| label)
        .unwrap_or("");
    render_metric_template(template, label, label_short, &parts.value, &parts.unit)
}

/// 内置标签（full / compact）；返回 `(标签, 是否与数值间留空格)`。隐藏档不调用。
fn builtin_label(id: MetricId, label_style: &str) -> Option<(&'static str, bool)> {
    let compact = label_style == "compact";
    match id {
        MetricId::Downlink => Some(("↓", false)),
        MetricId::Uplink => Some(("↑", false)),
        MetricId::TodayTotal => Some(("Σ", false)),
        MetricId::WeekTotal => Some((if compact { "周" } else { "本周" }, true)),
        MetricId::Cpu => Some((if compact { "C" } else { "CPU" }, true)),
        MetricId::Gpu => Some((if compact { "G" } else { "GPU" }, true)),
        MetricId::Memory => Some((if compact { "M" } else { "MEM" }, true)),
        MetricId::Pressure => Some((if compact { "压" } else { "压力" }, true)),
        MetricId::Disk => Some((if compact { "盘" } else { "磁盘" }, true)),
        MetricId::Temp => Some((if compact { "温" } else { "温度" }, true)),
        MetricId::Power => Some((if compact { "功" } else { "功耗" }, true)),
        MetricId::Wifi => Some(("Wi‑Fi", true)),
        MetricId::Battery => Some((if compact { "电" } else { "电池" }, true)),
        MetricId::Load => Some((if compact { "负" } else { "负载" }, true)),
        MetricId::TokenToday => Some((if compact { "T" } else { "Token" }, true)),
        MetricId::Token7d => Some((if compact { "T7" } else { "7天" }, true)),
        MetricId::CacheHitRate => Some((if compact { "命" } else { "命中" }, true)),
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
        metric_templates: &empty,
        sparkline_metric: SPARKLINE_AUTO,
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
    render_title_with_token(config, options, snap, None)
}

/// 带 Token 数据的全量渲染；`token = None` 等同于旧 [`render_title_with`]（Token 三项显示 `—`）。
pub fn render_title_with_token(
    config: &MenubarConfig,
    options: &RenderOptions,
    snap: &MetricsSnapshot,
    token: Option<&MenubarToken>,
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
        .map(|id| {
            let template = options
                .metric_templates
                .get(id.as_str())
                .and_then(|raw| normalize_template(raw));
            match template {
                Some(template) => format_metric_template(
                    *id,
                    snap,
                    config.unit_compact,
                    &template,
                    options.custom_labels,
                    token,
                ),
                None => format_metric_styled_with_token(
                    *id,
                    snap,
                    config.unit_compact,
                    label_style,
                    custom_labels,
                    token,
                ),
            }
        })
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

/// 按 `menuBar.sparklineMetric` 选择：显式指标 id 直接用（不受 `menuBar.metrics` / showsCPU 限制）；
/// `none` / 旧值 `auto` / 未知 / 空 → 不叠加火花线（`None`）。
pub fn sparkline_metric_for(_config: &MenubarConfig, options: &RenderOptions) -> Option<MetricId> {
    MetricId::parse(options.sparkline_metric.trim())
}

/// 桌面端 Histories 每 tick 记录的 sparkline 当前值；`None` = 没有可画的数据（不写假 0）。
/// 只用于趋势（尺度无关）：disk 取磁盘空闲百分比（与「磁盘空闲」同向），wifi 取 RSSI。
pub fn sparkline_value(id: MetricId, snap: &MetricsSnapshot) -> Option<f32> {
    sparkline_value_with_token(id, snap, None)
}

/// 带 Token 数据的 sparkline 取值；Token 三项的真实序列来自 `MenubarToken`，缺失返回 `None`。
pub fn sparkline_value_with_token(
    id: MetricId,
    snap: &MetricsSnapshot,
    token: Option<&MenubarToken>,
) -> Option<f32> {
    let network = snap.network.as_ref();
    let value = match id {
        MetricId::Downlink => network.map(|n| n.rx_rate as f32),
        MetricId::Uplink => network.map(|n| n.tx_rate as f32),
        MetricId::TodayTotal => network.map(|n| n.today_rx.saturating_add(n.today_tx) as f32),
        MetricId::WeekTotal => None,
        MetricId::Cpu => Some(snap.cpu),
        MetricId::Gpu => snap.gpu.map(|gpu| gpu.usage),
        MetricId::Memory => Some(snap.mem_ratio()),
        MetricId::Pressure => snap.memory.pressure_percent,
        MetricId::Disk => snap.disk.and_then(|disk| {
            (disk.total > 0)
                .then(|| disk.total.saturating_sub(disk.used) as f32 / disk.total as f32 * 100.0)
        }),
        MetricId::Temp => snap.thermal.and_then(|thermal| thermal.cpu_temp_c),
        MetricId::Power => snap.thermal.and_then(|thermal| thermal.gpu_power_w),
        MetricId::Wifi => network
            .and_then(|n| n.wifi.as_ref())
            .map(|wifi| wifi.rssi as f32),
        MetricId::Battery => snap.battery.map(|battery| battery.percent as f32),
        MetricId::Load => Some(snap.load.one),
        MetricId::TokenToday => token.and_then(|t| t.today).map(|v| v as f32),
        MetricId::Token7d => token.and_then(|t| t.week).map(|v| v as f32),
        MetricId::CacheHitRate => token.and_then(|t| t.cache_hit_rate),
    };
    value.filter(|value| value.is_finite())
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

    static EMPTY_TEMPLATES: BTreeMap<String, String> = BTreeMap::new();

    fn templates(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(id, template)| (id.to_string(), template.to_string()))
            .collect()
    }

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
        let painted = up.as_chunks::<4>().0.iter().filter(|px| px[3] > 0).count();
        assert!(painted > 24, "至少每个 x 列画一笔，实际 {painted}");
        assert_ne!(up, down, "上升与下降的火花线必须不同");
        assert!(up
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| px[3] > 0)
            .all(|px| px[0] == 255 && px[1] == 255 && px[2] == 255));
        // 常数序列画中线（不是空图）
        let flat = sparkline_rgba(&[0.5; 24], w, h);
        assert!(flat.as_chunks::<4>().0.iter().any(|px| px[3] > 0));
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
            metric_templates: &EMPTY_TEMPLATES,
            sparkline_metric: SPARKLINE_NONE,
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

    #[test]
    fn metric_template_normalizes_trim_drops_unknown_blank_and_overlong() {
        assert_eq!(
            normalize_template("  {value}  "),
            Some("{value}".to_string())
        );
        assert_eq!(normalize_template("   "), None);
        let at_limit = "值".repeat(METRIC_TEMPLATE_MAX_CHARS);
        assert_eq!(normalize_template(&at_limit), Some(at_limit));
        let over_limit = "值".repeat(METRIC_TEMPLATE_MAX_CHARS + 1);
        assert_eq!(normalize_template(&over_limit), None);

        let raw = templates(&[
            ("cpu", " C:{value}{unit} "),
            ("bogus", "{value}"),
            ("load", "   "),
            ("memory", &over_limit),
            ("downlink", "↓ {value}{unit}"),
        ]);
        let normalized = normalize_metric_templates(&raw);
        assert_eq!(normalized.len(), 2);
        assert_eq!(normalized.get("cpu").unwrap(), "C:{value}{unit}");
        assert_eq!(normalized.get("downlink").unwrap(), "↓ {value}{unit}");
        assert!(!normalized.contains_key("bogus"));
        assert!(!normalized.contains_key("load"));
        assert!(!normalized.contains_key("memory"));
    }

    #[test]
    fn metric_template_replaces_only_whitelist_and_keeps_unknown_verbatim() {
        assert_eq!(
            render_metric_template("{label}|{labelShort}|{value}|{unit}", "CPU", "C", "12", "%"),
            "CPU|C|12|%"
        );
        // 未知占位符 / 未闭合的 `{` 原样保留；替换结果不递归展开。
        assert_eq!(
            render_metric_template(
                "[{label}] {value}{unit} {foo} {CPU} {} {value",
                "CPU",
                "C",
                "12",
                "%"
            ),
            "[CPU] 12% {foo} {CPU} {} {value"
        );
        assert_eq!(
            render_metric_template("{label}", "{value}", "", "12", "%"),
            "{value}"
        );
    }

    #[test]
    fn per_metric_templates_override_global_and_blank_or_overlong_fall_back() {
        let snap = snapshot_with_network();
        let config = config_with(&[
            MetricId::Downlink,
            MetricId::Cpu,
            MetricId::Memory,
            MetricId::Load,
        ]);
        let custom = templates(&[("cpu", "芯片")]);
        let metric_templates = templates(&[
            ("downlink", ""),
            ("cpu", " {labelShort}: {value}{unit} "),
            ("memory", "M={value}{unit}"),
            ("load", "{label}: {value}{unit}"),
        ]);
        let mut options = base_options(&custom);
        options.metric_templates = &metric_templates;
        assert_eq!(
            render_title_with(&config, &options, &snap),
            "↓12.5 K/s C: 12% M=50% —"
        );

        // {label} 取自定义前缀、{labelShort} 仍是内置短标签
        let renamed = templates(&[("cpu", "{label} {value}{unit}")]);
        let mut options = base_options(&custom);
        options.metric_templates = &renamed;
        assert_eq!(
            render_title_with(&config, &options, &snap),
            "↓12.5 K/s 芯片 12% MEM 50% —"
        );

        // 超长模板被渲染层丢弃 → 回退全局标签档
        let overlong = "x".repeat(METRIC_TEMPLATE_MAX_CHARS + 1);
        let overlong_templates = templates(&[("memory", &overlong)]);
        let mut options = base_options(&custom);
        options.metric_templates = &overlong_templates;
        assert_eq!(
            render_title_with(&config, &options, &snap),
            "↓12.5 K/s 芯片 12% MEM 50% —"
        );

        // per-metric 模板优先于全局 template=minimal，未设置模板的项仍按 minimal
        let memory_only = templates(&[("memory", "mem={value}{unit}")]);
        let mut minimal = base_options(&custom);
        minimal.template = "minimal";
        minimal.metric_templates = &memory_only;
        assert_eq!(
            render_title_with(&config, &minimal, &snap),
            "12.5 K/s 12% mem=50% —"
        );

        // 密度 / 布局仍在拼接层生效
        let mut spaced = base_options(&custom);
        spaced.density = "spacious";
        spaced.layout = "twoLine";
        spaced.metric_templates = &renamed;
        assert_eq!(
            render_title_with(&config, &spaced, &snap),
            "↓12.5 K/s · 芯片 12%\nMEM 50% · —"
        );
    }

    #[test]
    fn sparkline_selections_are_none_plus_every_metric_id() {
        assert_eq!(SPARKLINE_SELECTIONS.len(), MetricId::ALL.len() + 1);
        assert_eq!(SPARKLINE_SELECTIONS[0], SPARKLINE_NONE);
        assert!(!SPARKLINE_SELECTIONS.contains(&SPARKLINE_AUTO));
        let ids: Vec<&str> = MetricId::ALL.iter().map(|id| id.as_str()).collect();
        assert_eq!(&SPARKLINE_SELECTIONS[1..], ids.as_slice());
    }

    #[test]
    fn sparkline_metric_for_uses_explicit_selection_and_none_disables_overlay() {
        let config = config_with(&[MetricId::Downlink]);
        let empty = BTreeMap::new();
        let mut options = base_options(&empty);
        // 默认 none：即便勾选了可画指标也不叠加火花线。
        assert_eq!(sparkline_metric_for(&config, &options), None);
        assert_eq!(options.sparkline_metric, SPARKLINE_NONE);
        // 显式选择不要求该指标在 enabled 里
        options.sparkline_metric = "gpu";
        assert_eq!(sparkline_metric_for(&config, &options), Some(MetricId::Gpu));
        options.sparkline_metric = "cpu";
        assert_eq!(sparkline_metric_for(&config, &options), Some(MetricId::Cpu));
        options.sparkline_metric = "tokenToday";
        assert_eq!(
            sparkline_metric_for(&config, &options),
            Some(MetricId::TokenToday)
        );
        // none / 旧值 auto / 未知 / 空 → 不叠加
        for selection in ["none", "auto", "AUTO", "bogus", ""] {
            options.sparkline_metric = selection;
            options.shows_cpu = true;
            assert_eq!(
                sparkline_metric_for(&config, &options),
                None,
                "选择 {selection:?} 不应自动叠加火花线"
            );
        }
    }

    #[test]
    fn sparkline_value_maps_snapshot_and_never_fabricates_missing_series() {
        let snap = MetricsSnapshot {
            cpu: 0.25,
            mem_used: 3_000,
            mem_total: 10_000,
            network: Some(NetworkSnapshot {
                rx_rate: 1_500.0,
                tx_rate: 250.0,
                today_rx: 10_000,
                today_tx: 5_000,
                wifi: Some(crate::network::WifiLink {
                    ssid: "test".into(),
                    rssi: -61,
                    channel: 6,
                    tx_rate_mbps: 120.0,
                }),
                ..Default::default()
            }),
            gpu: Some(crate::system::GpuStats {
                usage: 0.4,
                ..Default::default()
            }),
            disk: Some(crate::system::DiskStats {
                used: 40,
                total: 100,
                ..Default::default()
            }),
            thermal: Some(crate::system::ThermalStats {
                cpu_temp_c: Some(52.0),
                gpu_power_w: Some(7.5),
            }),
            battery: Some(crate::system::BatteryStats {
                percent: 88,
                ..Default::default()
            }),
            memory: crate::system::MemoryBreakdown {
                pressure_percent: Some(35.0),
                ..Default::default()
            },
            load: crate::system::LoadAverage {
                one: 1.5,
                ..Default::default()
            },
            ..Default::default()
        };
        assert_eq!(sparkline_value(MetricId::Downlink, &snap), Some(1_500.0));
        assert_eq!(sparkline_value(MetricId::Uplink, &snap), Some(250.0));
        assert_eq!(sparkline_value(MetricId::TodayTotal, &snap), Some(15_000.0));
        assert_eq!(sparkline_value(MetricId::Cpu, &snap), Some(0.25));
        assert_eq!(sparkline_value(MetricId::Gpu, &snap), Some(0.4));
        assert_eq!(
            sparkline_value(MetricId::Memory, &snap),
            Some(snap.mem_ratio())
        );
        assert_eq!(sparkline_value(MetricId::Pressure, &snap), Some(35.0));
        let disk_free = sparkline_value(MetricId::Disk, &snap).unwrap();
        assert!(
            (disk_free - 60.0).abs() < 0.01,
            "磁盘空闲应为 60%，实际 {disk_free}"
        );
        assert_eq!(sparkline_value(MetricId::Temp, &snap), Some(52.0));
        assert_eq!(sparkline_value(MetricId::Power, &snap), Some(7.5));
        assert_eq!(sparkline_value(MetricId::Wifi, &snap), Some(-61.0));
        assert_eq!(sparkline_value(MetricId::Battery, &snap), Some(88.0));
        assert_eq!(sparkline_value(MetricId::Load, &snap), Some(1.5));
        for id in [
            MetricId::WeekTotal,
            MetricId::TokenToday,
            MetricId::Token7d,
            MetricId::CacheHitRate,
        ] {
            assert_eq!(
                sparkline_value(id, &snap),
                None,
                "{} 尚无序列，不能伪造",
                id.as_str()
            );
        }

        // 空快照：拿不到的整块都是 None；不把缺失画成 0
        let empty = MetricsSnapshot::default();
        for id in [
            MetricId::Downlink,
            MetricId::Uplink,
            MetricId::TodayTotal,
            MetricId::Gpu,
            MetricId::Pressure,
            MetricId::Disk,
            MetricId::Temp,
            MetricId::Power,
            MetricId::Wifi,
            MetricId::Battery,
        ] {
            assert_eq!(
                sparkline_value(id, &empty),
                None,
                "{} 缺失应为 None",
                id.as_str()
            );
        }
        assert_eq!(sparkline_value(MetricId::Cpu, &empty), Some(0.0));
        assert_eq!(sparkline_value(MetricId::Memory, &empty), Some(0.0));
        assert_eq!(sparkline_value(MetricId::Load, &empty), Some(0.0));
        // disk.total == 0 不能除零伪造
        let no_disk = MetricsSnapshot {
            disk: Some(crate::system::DiskStats::default()),
            ..Default::default()
        };
        assert_eq!(sparkline_value(MetricId::Disk, &no_disk), None);
    }

    fn token_fixture() -> MenubarToken {
        MenubarToken {
            today: Some(12_400_000),
            week: Some(1_200_000_000),
            cache_hit_rate: Some(0.93),
        }
    }

    #[test]
    fn token_metrics_render_real_values_and_missing_placeholder() {
        let snap = snapshot_with_network();
        let config = config_with(&[MetricId::Downlink, MetricId::TokenToday]);
        let empty = BTreeMap::new();
        let options = base_options(&empty);
        let token = token_fixture();
        let with_token = render_title_with_token(&config, &options, &snap, Some(&token));
        assert_eq!(with_token, "↓12.5 K/s Token 12.4 M");
        assert!(!with_token.contains(MISSING));
        // 旧入口 / token=None：真实缺失显示 —，不显示假 0
        assert_eq!(render_title_with(&config, &options, &snap), "↓12.5 K/s —");
        assert_eq!(
            render_title_with_token(&config, &options, &snap, None),
            "↓12.5 K/s —"
        );

        let all = config_with(&[MetricId::Token7d, MetricId::CacheHitRate]);
        assert_eq!(
            render_title_with_token(&all, &options, &snap, Some(&token)),
            "7天 1.2 B 命中 93%"
        );
        let mut compact = base_options(&empty);
        compact.label_style = "compact";
        assert_eq!(
            render_title_with_token(&all, &compact, &snap, Some(&token)),
            "T7 1.2 B 命 93%"
        );
        let mut hidden = base_options(&empty);
        hidden.label_style = "hidden";
        assert_eq!(
            render_title_with_token(&all, &hidden, &snap, Some(&token)),
            "1.2 B 93%"
        );
        // cache_hit_rate 缺失 / 非有限 → —（不伪造 0%）
        let no_rate = MenubarToken {
            cache_hit_rate: None,
            ..token
        };
        assert_eq!(
            render_title_with_token(&all, &options, &snap, Some(&no_rate)),
            "7天 1.2 B —"
        );
        let nan_rate = MenubarToken {
            cache_hit_rate: Some(f32::NAN),
            ..token
        };
        assert_eq!(
            render_title_with_token(&all, &options, &snap, Some(&nan_rate)),
            "7天 1.2 B —"
        );
    }

    #[test]
    fn token_formats_decimal_k_m_b() {
        let snap = MetricsSnapshot::default();
        let render = |today: Option<u64>| {
            let token = MenubarToken {
                today,
                ..Default::default()
            };
            format_metric_with_token(MetricId::TokenToday, &snap, true, Some(&token))
        };
        assert_eq!(render(None), MISSING);
        assert_eq!(render(Some(0)), "Token 0");
        assert_eq!(render(Some(999)), "Token 999");
        assert_eq!(render(Some(1_000)), "Token 1.0 K");
        assert_eq!(render(Some(12_400)), "Token 12.4 K");
        assert_eq!(render(Some(999_949)), "Token 999.9 K");
        assert_eq!(render(Some(999_950)), "Token 1.0 M");
        assert_eq!(render(Some(12_400_000)), "Token 12.4 M");
        assert_eq!(render(Some(1_200_000_000)), "Token 1.2 B");
        // 旧入口保持兼容：token=None 恒 —
        assert_eq!(format_metric(MetricId::TokenToday, &snap, true), MISSING);
    }

    #[test]
    fn token_template_placeholders_receive_value_and_unit() {
        let snap = MetricsSnapshot::default();
        let token = token_fixture();
        let config = config_with(&[
            MetricId::TokenToday,
            MetricId::Token7d,
            MetricId::CacheHitRate,
        ]);
        let custom = templates(&[("cpu", "芯片")]);
        let metric_templates = templates(&[
            ("tokenToday", "{labelShort}:{value}{unit}"),
            ("token7d", "{label}={value}{unit}"),
            ("cacheHitRate", "{label}:{value}{unit}"),
        ]);
        let mut options = base_options(&custom);
        options.metric_templates = &metric_templates;
        assert_eq!(
            render_title_with_token(&config, &options, &snap, Some(&token)),
            "T:12.4 M 7天=1.2 B 命中:93%"
        );
        // 缺 Token 数据时固定 —，不套模板
        assert_eq!(
            render_title_with_token(&config, &options, &snap, None),
            "— — —"
        );
    }

    #[test]
    fn every_metric_has_full_and_compact_builtin_labels() {
        let expected = [
            (MetricId::Downlink, "↓", "↓", false),
            (MetricId::Uplink, "↑", "↑", false),
            (MetricId::TodayTotal, "Σ", "Σ", false),
            (MetricId::WeekTotal, "本周", "周", true),
            (MetricId::Cpu, "CPU", "C", true),
            (MetricId::Gpu, "GPU", "G", true),
            (MetricId::Memory, "MEM", "M", true),
            (MetricId::Pressure, "压力", "压", true),
            (MetricId::Disk, "磁盘", "盘", true),
            (MetricId::Temp, "温度", "温", true),
            (MetricId::Power, "功耗", "功", true),
            (MetricId::Wifi, "Wi‑Fi", "Wi‑Fi", true),
            (MetricId::Battery, "电池", "电", true),
            (MetricId::Load, "负载", "负", true),
            (MetricId::TokenToday, "Token", "T", true),
            (MetricId::Token7d, "7天", "T7", true),
            (MetricId::CacheHitRate, "命中", "命", true),
        ];
        assert_eq!(expected.len(), MetricId::ALL.len());
        for id in MetricId::ALL {
            let row = expected
                .iter()
                .find(|(metric, ..)| *metric == id)
                .unwrap_or_else(|| panic!("{} 缺少标签", id.as_str()));
            assert_eq!(builtin_label(id, "full"), Some((row.1, row.3)));
            assert_eq!(builtin_label(id, "compact"), Some((row.2, row.3)));
        }
    }

    #[test]
    fn sparkline_value_with_token_uses_real_token_series_and_never_fabricates() {
        let snap = MetricsSnapshot::default();
        let token = MenubarToken {
            today: Some(0),
            week: Some(1_200_000),
            cache_hit_rate: Some(0.93),
        };
        assert_eq!(
            sparkline_value_with_token(MetricId::TokenToday, &snap, Some(&token)),
            Some(0.0)
        );
        assert_eq!(
            sparkline_value_with_token(MetricId::Token7d, &snap, Some(&token)),
            Some(1_200_000.0)
        );
        assert_eq!(
            sparkline_value_with_token(MetricId::CacheHitRate, &snap, Some(&token)),
            Some(0.93)
        );
        for id in [
            MetricId::TokenToday,
            MetricId::Token7d,
            MetricId::CacheHitRate,
        ] {
            assert_eq!(sparkline_value(id, &snap), None, "旧入口不伪造 Token 序列");
            assert_eq!(sparkline_value_with_token(id, &snap, None), None);
            assert_eq!(
                sparkline_value_with_token(id, &snap, Some(&MenubarToken::default())),
                None
            );
        }
        let nan_rate = MenubarToken {
            cache_hit_rate: Some(f32::NAN),
            ..token
        };
        assert_eq!(
            sparkline_value_with_token(MetricId::CacheHitRate, &snap, Some(&nan_rate)),
            None
        );
    }
}
