//! 设置模型 v2：分段结构、键表、归一化与迁移计划（纯逻辑，零 IO）。
//!
//! 契约：`docs/16-M8契约.md` §2（76 行设置项）/ §3（数据模型）/ §4（迁移）。
//! 与旧 `crate::settings`（菜单栏 + 剪贴板落盘）并存：本模块只提供 v2 的纯值模型，
//! 读写与原子落盘由 desktop 层负责，避免 core 依赖文件系统。
//!
//! 分段约定：`Section` 是设置窗口侧栏分类（契约 §1），不是 JSON 顶层字段名；
//! 顶层字段名严格对齐契约里的点号路径（`menuBar.*`、`systemMonitor.*` 等）。

use serde::{Deserialize, Serialize};

use crate::menubar::MetricId;

pub mod features;
pub mod general;
pub mod keys;
pub mod migrate;
pub mod notify;
pub mod permissions;
pub mod services;

pub use features::{
    AfterCaptureSettings, ClipboardSettings, PanelSettings, SnipSettings, TransferSettings,
};
pub use general::{
    AppearanceSettings, DisplaySettings, GeneralSettings, MenuBarSettings, OrderSettings,
    ScrollSettings,
};
pub use keys::{
    all_keys, key_by_path, ContractRow, KeyDef, KeyDefault, KeyKind, Storage, Unit, CONTRACT_ROWS,
    KEYS,
};
pub use migrate::{plan, KeyReport, LegacyInput, MigrationPlan, MigrationReport, Outcome};
pub use notify::{EventConfig, NotificationEvent, NotifySettings, Throttle};
pub use services::{
    AboutSettings, BillingSettings, HarnessSettings, MigrationState, SystemMonitorSettings,
    TokenSettings, UpdateSettings,
};

/// 冻结的 schema 版本：读入缺 `version` 的旧文件按 1 处理，迁移后写 3。
pub const VERSION: u32 = 3;

/// 设置窗口分类（契约 §1 的 11 分类去掉 P1/P2 未落地的 providers/permissions 细分，
/// 但保留 billing/token 等 9 个 P0/P1 段 + 互传段，供迁移报告归类）。
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
pub enum Section {
    General,
    Appearance,
    Clipboard,
    Snip,
    Transfer,
    Token,
    Billing,
    Notify,
    System,
    About,
}

impl Section {
    pub const ALL: [Section; 10] = [
        Section::General,
        Section::Appearance,
        Section::Clipboard,
        Section::Snip,
        Section::Transfer,
        Section::Token,
        Section::Billing,
        Section::Notify,
        Section::System,
        Section::About,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Section::General => "general",
            Section::Appearance => "appearance",
            Section::Clipboard => "clipboard",
            Section::Snip => "snip",
            Section::Transfer => "transfer",
            Section::Token => "token",
            Section::Billing => "billing",
            Section::Notify => "notify",
            Section::System => "system",
            Section::About => "about",
        }
    }
}

/// 归一化：非法值回落默认、数值夹紧、枚举归位。所有分段统一实现，便于逐段单测。
pub trait Normalize {
    fn normalize(&mut self);
}

/// 设置模型 v2 根结构；任何字段缺失都按默认值补齐（`serde(default)` 逐段）。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct SettingsV2 {
    /// schema 版本；读入 1 或缺失时迁移到 [`VERSION`]。
    pub version: u32,
    pub general: GeneralSettings,
    pub appearance: AppearanceSettings,
    pub menu_bar: MenuBarSettings,
    pub display: DisplaySettings,
    pub settings: OrderSettings,
    pub scroll: ScrollSettings,
    pub clipboard: ClipboardSettings,
    /// M16.4 · G13：面板最后位置（`panel.lastPosition`，归一化 "x,y"）。
    pub panel: PanelSettings,
    pub snip: SnipSettings,
    pub transfer: TransferSettings,
    pub token: TokenSettings,
    /// 契约第 68 行：`harness.sessionsRootPath` 是顶层键（与 token 段并列）。
    pub harness: HarnessSettings,
    pub billing: BillingSettings,
    pub notify: NotifySettings,
    pub system_monitor: SystemMonitorSettings,
    pub update: UpdateSettings,
    pub migration: MigrationState,
}

impl Default for SettingsV2 {
    fn default() -> Self {
        Self {
            version: VERSION,
            general: GeneralSettings::default(),
            appearance: AppearanceSettings::default(),
            menu_bar: MenuBarSettings::default(),
            display: DisplaySettings::default(),
            settings: OrderSettings::default(),
            scroll: ScrollSettings::default(),
            clipboard: ClipboardSettings::default(),
            panel: PanelSettings::default(),
            snip: SnipSettings::default(),
            transfer: TransferSettings::default(),
            token: TokenSettings::default(),
            harness: HarnessSettings::default(),
            billing: BillingSettings::default(),
            notify: NotifySettings::default(),
            system_monitor: SystemMonitorSettings::default(),
            update: UpdateSettings::default(),
            migration: MigrationState::default(),
        }
    }
}

impl SettingsV2 {
    /// 全量归一化：每个分段的非法值回落默认，最后统一版本号与镜像键。
    pub fn normalized(&self) -> Self {
        let mut next = self.clone();
        next.normalize();
        next
    }

    /// 从 JSON 值解析；损坏或类型不符时整份回默认（保留 `settings.rs:25-30` 口径）。
    pub fn from_value(value: &serde_json::Value) -> Self {
        let legacy = value.get("menuBar");
        let mut next: Self = serde_json::from_value(value.clone()).unwrap_or_default();
        // M20.1：v2 及更早的存档里工具条位置默认是 top（旧默认），升 v3 时一次性归到新默认 bottom。
        // 显式 top 也归新默认（用户可在设置里改回）；v3 存档保留用户选择。
        let input_version = value
            .get("version")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(1);
        if input_version < u64::from(VERSION)
            && next
                .snip
                .toolbar
                .position
                .trim()
                .eq_ignore_ascii_case("top")
        {
            next.snip.toolbar.position = "bottom".into();
        }
        // M16.2：旧菜单栏三键（alertsEnabled / cpuAlert / memoryAlert）已从键表与模型删除。
        // 仅当旧总开关为 true 时把 cpu / memory 两个子开关 opt-in 映射进 systemAlertRules；
        // 旧默认全 false 或字段缺失时不动新默认（旧 4 条仍启用）。读取后旧字段自然被忽略，幂等。
        let master = legacy
            .and_then(|menu_bar| menu_bar.get("alertsEnabled"))
            .and_then(serde_json::Value::as_bool);
        if master == Some(true) {
            let flag = |key: &str| {
                legacy
                    .and_then(|menu_bar| menu_bar.get(key))
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false)
            };
            next.notify.system_alert_rules.cpu.enabled = flag("cpuAlert");
            next.notify.system_alert_rules.memory.enabled = flag("memoryAlert");
        }
        next
    }

    /// 序列化为 JSON 值；失败时回默认对象的序列化结果（纯逻辑不 panic）。
    pub fn to_value(&self) -> serde_json::Value {
        serde_json::to_value(self).unwrap_or(serde_json::Value::Null)
    }
}

impl Normalize for SettingsV2 {
    fn normalize(&mut self) {
        self.version = VERSION;
        self.general.normalize();
        self.appearance.normalize();
        self.menu_bar.normalize();
        self.display.normalize();
        self.scroll.normalize();
        self.clipboard.normalize();
        self.panel.normalize();
        self.snip.normalize();
        self.transfer.normalize();
        self.token.normalize();
        self.harness.normalize();
        self.billing.normalize();
        self.notify.normalize();
        self.system_monitor.normalize();
        self.update.normalize();
        self.migration.normalize();
        // M19：旧 `showsCPU` 不再隐式注入——加载时若为 true 且 metrics 无 cpu 则追加一次，随后恒置 false。
        if self.system_monitor.menu_bar.shows_cpu {
            if !self
                .menu_bar
                .metrics
                .iter()
                .any(|id| id == MetricId::Cpu.as_str())
            {
                self.menu_bar
                    .metrics
                    .push(MetricId::Cpu.as_str().to_string());
            }
            self.system_monitor.menu_bar.shows_cpu = false;
        }
        // 契约第 10 行：勾选与排序是同一份有序数组，两把键必须镜像。
        self.settings.order.menu_bar.metrics = self.menu_bar.metrics.clone();
    }
}

/// 条数 / 天数：≤0 或非法回默认（契约 §3 规则 2）。
pub(crate) fn positive_or(value: i64, fallback: i64) -> i64 {
    if value <= 0 {
        fallback
    } else {
        value
    }
}

/// 容量：0 表示不限；负值回默认。
pub(crate) fn non_negative_or(value: i64, fallback: i64) -> i64 {
    if value < 0 {
        fallback
    } else {
        value
    }
}

/// 整数夹紧（含边界）。
pub(crate) fn clamp_i64(value: i64, min: i64, max: i64) -> i64 {
    value.clamp(min, max)
}

/// 浮点夹紧；`NaN` / 无穷回默认。
pub(crate) fn clamp_f64(value: f64, min: f64, max: f64, fallback: f64) -> f64 {
    if value.is_finite() {
        value.clamp(min, max)
    } else {
        fallback
    }
}

/// 枚举归位：大小写/空白容错，未知值回默认（契约 §3 规则 2）。
pub(crate) fn one_of(value: &mut String, allowed: &[&str], default: &str) {
    let trimmed = value.trim();
    let hit = allowed
        .iter()
        .find(|item| item.eq_ignore_ascii_case(trimmed));
    *value = match hit {
        Some(item) => (*item).to_string(),
        None => default.to_string(),
    };
}

/// 字符串列表归一：去空白、去空项、按首次出现去重（保序）。
pub(crate) fn dedupe_trim(values: &mut Vec<String>) {
    let mut seen: Vec<String> = Vec::new();
    for value in values.iter() {
        let item = value.trim();
        if !item.is_empty() && !seen.iter().any(|seen| seen == item) {
            seen.push(item.to_string());
        }
    }
    *values = seen;
}

/// 指标白名单：保留已知 id、按输入顺序去重，未知 id 丢弃（`menubar::parse_enabled` 同口径）。
pub(crate) fn metric_ids(values: &mut Vec<String>) {
    dedupe_trim(values);
    values.retain(|item| MetricId::parse(item).is_some());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_version_is_frozen_three() {
        assert_eq!(SettingsV2::default().version, VERSION);
        assert_eq!(VERSION, 3);
    }

    #[test]
    fn toolbar_default_position_is_bottom_and_invalid_falls_back_to_bottom() {
        assert_eq!(SettingsV2::default().snip.toolbar.position, "bottom");
        let mut invalid = SettingsV2::default();
        invalid.snip.toolbar.position = "diagonal".into();
        invalid.normalize();
        assert_eq!(invalid.snip.toolbar.position, "bottom");
    }

    #[test]
    fn v2_toolbar_top_migrates_to_bottom_on_read() {
        for raw in [
            serde_json::json!({
                "version": 2,
                "snip": { "toolbar": { "position": "top", "pinned": true } }
            }),
            serde_json::json!({
                "snip": { "toolbar": { "position": " TOP " } }
            }),
        ] {
            let migrated = SettingsV2::from_value(&raw);
            assert_eq!(migrated.normalized().version, 3);
            assert_eq!(migrated.snip.toolbar.position, "bottom");
        }
        let pinned = serde_json::json!({
            "version": 2,
            "snip": { "toolbar": { "position": "top", "pinned": true } }
        });
        assert!(
            SettingsV2::from_value(&pinned).snip.toolbar.pinned,
            "迁移只改位置"
        );
        // 完整存档形状（各段齐全 + migration 标记）：同样只迁位置，其它字段不动。
        let mut old = SettingsV2::default().to_value();
        old["version"] = serde_json::json!(2);
        old["snip"]["toolbar"]["position"] = serde_json::json!("top");
        let mut migrated = SettingsV2::from_value(&old);
        assert_eq!(migrated.snip.toolbar.position, "bottom");
        assert_eq!(migrated.normalized().version, 3);
        migrated.snip.toolbar.position = "top".into();
        assert_eq!(
            migrated.normalized().snip.toolbar.position,
            "top",
            "落盘后的 v3 存档再改回 top 不再迁移"
        );
    }

    #[test]
    fn v2_explicit_toolbar_positions_are_preserved() {
        for position in ["bottom", "left", "right"] {
            let raw = serde_json::json!({
                "version": 2,
                "snip": { "toolbar": { "position": position } }
            });
            assert_eq!(SettingsV2::from_value(&raw).snip.toolbar.position, position);
        }
    }

    #[test]
    fn v3_toolbar_top_is_kept() {
        let raw = serde_json::json!({
            "version": 3,
            "snip": { "toolbar": { "position": "top" } }
        });
        let parsed = SettingsV2::from_value(&raw).normalized();
        assert_eq!(
            parsed.snip.toolbar.position, "top",
            "v3 的 top 是用户显式选择"
        );
        assert_eq!(parsed.version, 3);
    }

    #[test]
    fn default_is_idempotent_under_normalize() {
        let default = SettingsV2::default();
        assert_eq!(default.normalized(), default);
    }

    #[test]
    fn json_round_trip_preserves_every_field() {
        let default = SettingsV2::default();
        let value = default.to_value();
        assert_eq!(SettingsV2::from_value(&value), default);
    }

    #[test]
    fn broken_value_falls_back_to_default() {
        assert_eq!(
            SettingsV2::from_value(&serde_json::json!("not a settings object")),
            SettingsV2::default()
        );
        assert_eq!(
            SettingsV2::from_value(&serde_json::json!({ "clipboard": 7 })),
            SettingsV2::default()
        );
    }

    #[test]
    fn missing_sections_are_filled_with_defaults() {
        let parsed = SettingsV2::from_value(&serde_json::json!({
            "clipboard": { "maxItems": 42 }
        }));
        assert_eq!(parsed.clipboard.max_items, 42);
        assert_eq!(parsed.appearance, AppearanceSettings::default());
        assert_eq!(parsed.notify, NotifySettings::default());
    }

    #[test]
    fn version_one_is_upgraded_on_normalize() {
        let old = SettingsV2 {
            version: 1,
            ..SettingsV2::default()
        };
        assert_eq!(old.normalized().version, VERSION);
    }

    #[test]
    fn helpers_clamp_and_default() {
        assert_eq!(positive_or(0, 500), 500);
        assert_eq!(positive_or(-3, 30), 30);
        assert_eq!(positive_or(12, 30), 12);
        assert_eq!(non_negative_or(-1, 100), 100);
        assert_eq!(non_negative_or(0, 100), 0);
        assert_eq!(clamp_i64(9, 1, 5), 5);
        assert_eq!(clamp_f64(f64::NAN, 0.0, 1.0, 0.5), 0.5);
        assert_eq!(clamp_f64(1.7, 0.0, 1.0, 0.5), 1.0);
    }

    #[test]
    fn enum_fallback_and_list_dedupe() {
        let mut value = "  FANCY ".to_string();
        one_of(&mut value, &["a", "b"], "b");
        assert_eq!(value, "b");

        let mut list = vec![
            " cpu ".to_string(),
            "cpu".to_string(),
            String::new(),
            "gpu".to_string(),
        ];
        dedupe_trim(&mut list);
        assert_eq!(list, vec!["cpu", "gpu"]);
    }

    #[test]
    fn metric_ids_drop_unknown_and_keep_order() {
        let mut list = vec!["gpu".into(), "nope".into(), "cpu".into(), "gpu".into()];
        metric_ids(&mut list);
        assert_eq!(list, vec!["gpu", "cpu"]);
    }

    #[test]
    fn metric_order_mirrors_menu_bar_metrics() {
        let mut settings = SettingsV2::default();
        settings.menu_bar.metrics = vec!["gpu".into(), "cpu".into()];
        let normalized = settings.normalized();
        assert_eq!(
            normalized.settings.order.menu_bar.metrics,
            normalized.menu_bar.metrics
        );
    }

    #[test]
    fn shows_cpu_is_merged_into_metrics_once_and_always_cleared() {
        let mut settings = SettingsV2::default();
        settings.menu_bar.metrics = vec!["downlink".into(), "uplink".into()];
        settings.system_monitor.menu_bar.shows_cpu = true;
        let first = settings.normalized();
        assert_eq!(first.menu_bar.metrics, vec!["downlink", "uplink", "cpu"]);
        assert!(!first.system_monitor.menu_bar.shows_cpu);
        assert_eq!(
            first.settings.order.menu_bar.metrics,
            first.menu_bar.metrics
        );
        // 幂等：再次归一化不重复追加
        let second = first.normalized();
        assert_eq!(second.menu_bar.metrics, vec!["downlink", "uplink", "cpu"]);
        assert!(!second.system_monitor.menu_bar.shows_cpu);

        // 已勾选 cpu：保持原位、不重复
        let mut with_cpu = SettingsV2::default();
        with_cpu.menu_bar.metrics = vec!["cpu".into(), "downlink".into()];
        with_cpu.system_monitor.menu_bar.shows_cpu = true;
        let merged = with_cpu.normalized();
        assert_eq!(merged.menu_bar.metrics, vec!["cpu", "downlink"]);
        assert!(!merged.system_monitor.menu_bar.shows_cpu);

        // metrics 空数组合法：showsCPU=false 保持空；true 只追加一次 cpu。
        let mut empty = SettingsV2::default();
        empty.menu_bar.metrics.clear();
        let kept = empty.normalized();
        assert!(kept.menu_bar.metrics.is_empty());
        assert!(kept.settings.order.menu_bar.metrics.is_empty());
        empty.system_monitor.menu_bar.shows_cpu = true;
        assert_eq!(empty.normalized().menu_bar.metrics, vec!["cpu"]);
    }

    #[test]
    fn legacy_auto_sparkline_and_empty_metrics_normalize_on_load() {
        let parsed = SettingsV2::from_value(&serde_json::json!({
            "menuBar": { "sparklineMetric": "auto", "metrics": [] }
        }));
        let normalized = parsed.normalized();
        assert_eq!(normalized.menu_bar.sparkline_metric, "none");
        assert!(normalized.menu_bar.metrics.is_empty());
        assert!(normalized.settings.order.menu_bar.metrics.is_empty());
    }
}
