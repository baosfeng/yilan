//! 通用、外观、菜单栏样式、面板顺序、平滑滚动（契约 §2 第 1–17 行）。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::menubar::{normalize_metric_templates, SPARKLINE_NONE, SPARKLINE_SELECTIONS};

use super::{clamp_f64, clamp_i64, dedupe_trim, metric_ids, one_of, Normalize};

/// 开机自启「意图」；系统登记态以平台查询为准（契约 §6）。
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct GeneralSettings {
    pub launch_at_startup: bool,
    /// M24 · D5：首次使用 onboarding 已完成 / 跳过的标记（默认 false）。
    pub onboarding_completed: bool,
}

impl Normalize for GeneralSettings {
    fn normalize(&mut self) {}
}

/// 主题：契约 §2 第 15 行冻结键 `appearance.theme` 与 §6 `appearance.color_scheme` 名称不一致，
/// 这里统一落在一把冻结键上，取值为并集：三套旧主题值保留兼容，M8 只消费 system/light/dark。
pub const THEMES: [&str; 6] = ["apple", "graphite", "cream", "system", "light", "dark"];
/// 渲染帧率档：low / standard / high。
pub const RENDER_TIERS: [&str; 3] = ["low", "standard", "high"];

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AppearanceSettings {
    pub theme: String,
    /// 玻璃拟态覆盖；新仓无玻璃层，仅存档旧意图（默认 true = 跟随）。
    pub glass_override: bool,
    pub render_tier: String,
}

impl Default for AppearanceSettings {
    fn default() -> Self {
        Self {
            theme: "apple".to_string(),
            glass_override: true,
            render_tier: "standard".to_string(),
        }
    }
}

impl Normalize for AppearanceSettings {
    fn normalize(&mut self) {
        one_of(&mut self.theme, &THEMES, "apple");
        one_of(&mut self.render_tier, &RENDER_TIERS, "standard");
    }
}

/// 菜单栏密度 / 单位 / 标签 / 布局档（契约 §2 第 4–9 行）。
pub const DENSITIES: [&str; 3] = crate::menubar::DENSITIES;
pub const UNIT_STYLES: [&str; 2] = ["short", "full"];
pub const LABEL_STYLES: [&str; 3] = crate::menubar::LABEL_STYLES;
pub const LAYOUTS: [&str; 2] = crate::menubar::LAYOUTS;
pub const TEMPLATES: [&str; 3] = crate::menubar::TEMPLATES;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct MenuBarSettings {
    /// 快捷模板；契约 §4.3 明确此键不参与老偏好迁移。
    pub template: String,
    pub density: String,
    pub unit_style: String,
    pub label_style: String,
    pub layout: String,
    /// 逐项自定义前缀：metricId -> 前缀文本。
    pub custom_labels: BTreeMap<String, String>,
    /// 每指标模板：metricId -> 白名单占位符模板串；空 map = 全部回退全局模板。
    pub metric_templates: BTreeMap<String, String>,
    /// 托盘 sparkline 指标：`none`（不叠加，默认）或 17 指标 id 之一；旧值 `auto` 加载归一为 `none`。
    pub sparkline_metric: String,
    /// 勾选 + 顺序（有序数组）；与 `settings.order.menuBar.metrics` 镜像。
    pub metrics: Vec<String>,
}

/// 契约第 10 行默认「前 4 项」；取 `MetricId::ALL` 的前四项。
pub fn default_menu_bar_metrics() -> Vec<String> {
    vec![
        "downlink".to_string(),
        "uplink".to_string(),
        "todayTotal".to_string(),
        "weekTotal".to_string(),
    ]
}

impl Default for MenuBarSettings {
    fn default() -> Self {
        Self {
            template: "default".to_string(),
            density: "compact".to_string(),
            unit_style: "short".to_string(),
            label_style: "full".to_string(),
            layout: "singleLine".to_string(),
            custom_labels: BTreeMap::new(),
            metric_templates: BTreeMap::new(),
            sparkline_metric: SPARKLINE_NONE.to_string(),
            metrics: default_menu_bar_metrics(),
        }
    }
}

impl Normalize for MenuBarSettings {
    fn normalize(&mut self) {
        one_of(&mut self.template, &TEMPLATES, "default");
        one_of(&mut self.density, &DENSITIES, "compact");
        one_of(&mut self.unit_style, &UNIT_STYLES, "short");
        one_of(&mut self.label_style, &LABEL_STYLES, "full");
        one_of(&mut self.layout, &LAYOUTS, "singleLine");
        // M19：空 metrics 合法（= 只显示托盘图标），不再回落默认 4 项。
        metric_ids(&mut self.metrics);
        self.custom_labels
            .retain(|key, value| !key.trim().is_empty() && !value.trim().is_empty());
        for value in self.custom_labels.values_mut() {
            *value = value.trim().to_string();
        }
        self.metric_templates = normalize_metric_templates(&self.metric_templates);
        one_of(
            &mut self.sparkline_metric,
            &SPARKLINE_SELECTIONS,
            SPARKLINE_NONE,
        );
    }
}

/// 数值单位档（契约第 3 行，默认 `automatic`）。
pub const NUMBER_UNIT_STYLES: [&str; 3] = ["automatic", "short", "full"];

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct DisplaySettings {
    pub number_unit_style: String,
}

impl Default for DisplaySettings {
    fn default() -> Self {
        Self {
            number_unit_style: "automatic".to_string(),
        }
    }
}

impl Normalize for DisplaySettings {
    fn normalize(&mut self) {
        one_of(
            &mut self.number_unit_style,
            &NUMBER_UNIT_STYLES,
            "automatic",
        );
    }
}

/// 面板页签默认四项：网络 / 额度 / Token / 系统，与 UI 页签栏一致。
/// 剪贴板与截图不再上页签栏（托盘菜单与热键仍可经 `?tab=clipboard` / `?tab=snip` 打开），
/// 因此也不参与 `settings.order.panelTabs` 的顺序设置。
pub const DEFAULT_PANEL_TABS: [&str; 4] = ["network", "billing", "token", "system"];

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct OrderSettings {
    pub order: OrderLists,
}

impl Normalize for OrderSettings {
    fn normalize(&mut self) {
        self.order.normalize();
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct OrderLists {
    pub panel_tabs: Vec<String>,
    pub menu_bar: MenuBarOrder,
}

impl Default for OrderLists {
    fn default() -> Self {
        Self {
            panel_tabs: DEFAULT_PANEL_TABS.iter().map(|id| id.to_string()).collect(),
            menu_bar: MenuBarOrder::default(),
        }
    }
}

impl Normalize for OrderLists {
    fn normalize(&mut self) {
        dedupe_trim(&mut self.panel_tabs);
        self.panel_tabs
            .retain(|id| DEFAULT_PANEL_TABS.contains(&id.as_str()));
        if self.panel_tabs.is_empty() {
            self.panel_tabs = DEFAULT_PANEL_TABS.iter().map(|id| id.to_string()).collect();
        }
        self.menu_bar.normalize();
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct MenuBarOrder {
    pub metrics: Vec<String>,
}

impl Default for MenuBarOrder {
    fn default() -> Self {
        Self {
            metrics: default_menu_bar_metrics(),
        }
    }
}

impl Normalize for MenuBarOrder {
    fn normalize(&mut self) {
        metric_ids(&mut self.metrics);
    }
}

/// 平滑滚动参数（契约第 13 行）；时长统一毫秒。
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ScrollSettings {
    pub smoothing: SmoothingSettings,
}

impl Normalize for ScrollSettings {
    fn normalize(&mut self) {
        self.smoothing.normalize();
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct SmoothingSettings {
    pub enabled: bool,
    pub speed_gain: f64,
    pub duration: i64,
    pub min_step: f64,
    pub reverse: bool,
}

impl Default for SmoothingSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            speed_gain: 1.0,
            duration: 300,
            min_step: 0.5,
            reverse: false,
        }
    }
}

impl Normalize for SmoothingSettings {
    fn normalize(&mut self) {
        self.speed_gain = clamp_f64(self.speed_gain, 0.1, 10.0, 1.0);
        self.duration = clamp_i64(self.duration, 0, 2_000);
        self.min_step = clamp_f64(self.min_step, 0.0, 100.0, 0.5);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn general_defaults_follow_contract() {
        let settings = GeneralSettings::default();
        assert!(!settings.launch_at_startup);
    }

    #[test]
    fn appearance_unknown_theme_and_tier_fall_back() {
        let mut appearance = AppearanceSettings {
            theme: "neon".into(),
            glass_override: false,
            render_tier: "ultra".into(),
        };
        appearance.normalize();
        assert_eq!(appearance.theme, "apple");
        assert_eq!(appearance.render_tier, "standard");
        assert!(!appearance.glass_override);
    }

    #[test]
    fn appearance_accepts_system_color_scheme_values() {
        let mut appearance = AppearanceSettings {
            theme: "DARK".into(),
            ..AppearanceSettings::default()
        };
        appearance.normalize();
        assert_eq!(appearance.theme, "dark");
    }

    #[test]
    fn menu_bar_unknown_style_falls_back() {
        let mut menu_bar = MenuBarSettings {
            template: "fancy".into(),
            density: "huge".into(),
            unit_style: "tiny".into(),
            label_style: "iconOnly".into(),
            layout: "grid".into(),
            ..MenuBarSettings::default()
        };
        menu_bar.normalize();
        assert_eq!(menu_bar.template, "default");
        assert_eq!(menu_bar.density, "compact");
        assert_eq!(menu_bar.unit_style, "short");
        assert_eq!(menu_bar.label_style, "full");
        assert_eq!(menu_bar.layout, "singleLine");
    }

    #[test]
    fn menu_bar_accepts_three_densities_and_two_layouts() {
        for density in DENSITIES {
            let mut menu_bar = MenuBarSettings {
                density: density.to_string(),
                ..MenuBarSettings::default()
            };
            menu_bar.normalize();
            assert_eq!(menu_bar.density, density);
        }
        for layout in LAYOUTS {
            let mut menu_bar = MenuBarSettings {
                layout: layout.to_string(),
                ..MenuBarSettings::default()
            };
            menu_bar.normalize();
            assert_eq!(menu_bar.layout, layout);
        }
        assert_eq!(DENSITIES.len(), 3);
        assert_eq!(MenuBarSettings::default().density, "compact");
    }

    #[test]
    fn menu_bar_metrics_drop_unknown_and_allow_empty() {
        let mut menu_bar = MenuBarSettings {
            metrics: vec!["gpu".into(), "nope".into(), "gpu".into()],
            ..MenuBarSettings::default()
        };
        menu_bar.normalize();
        assert_eq!(menu_bar.metrics, vec!["gpu"]);

        // M19：空数组合法（= 只显示托盘图标），归一化不得回落默认 4 项。
        menu_bar.metrics.clear();
        menu_bar.normalize();
        assert!(menu_bar.metrics.is_empty());

        let mut unknown_only = MenuBarSettings {
            metrics: vec!["nope".into(), "  ".into()],
            ..MenuBarSettings::default()
        };
        unknown_only.normalize();
        assert!(unknown_only.metrics.is_empty());
    }

    #[test]
    fn custom_labels_trim_and_drop_blank() {
        let mut menu_bar = MenuBarSettings::default();
        menu_bar.custom_labels.insert("cpu".into(), " 芯片 ".into());
        menu_bar.custom_labels.insert("gpu".into(), "   ".into());
        menu_bar.normalize();
        assert_eq!(menu_bar.custom_labels.get("cpu").unwrap(), "芯片");
        assert!(!menu_bar.custom_labels.contains_key("gpu"));
    }

    #[test]
    fn metric_templates_trim_and_drop_unknown_blank_and_overlong() {
        let mut menu_bar = MenuBarSettings::default();
        menu_bar
            .metric_templates
            .insert("cpu".into(), " {label} {value}{unit} ".into());
        menu_bar
            .metric_templates
            .insert("bogus".into(), "{value}".into());
        menu_bar.metric_templates.insert("load".into(), "  ".into());
        menu_bar
            .metric_templates
            .insert("memory".into(), "x".repeat(65));
        menu_bar.normalize();
        assert_eq!(menu_bar.metric_templates.len(), 1);
        assert_eq!(
            menu_bar.metric_templates.get("cpu").unwrap(),
            "{label} {value}{unit}"
        );
    }

    #[test]
    fn sparkline_metric_accepts_whitelist_and_auto_or_unknown_falls_back_to_none() {
        let mut menu_bar = MenuBarSettings {
            sparkline_metric: " GPU ".into(),
            ..MenuBarSettings::default()
        };
        menu_bar.normalize();
        assert_eq!(menu_bar.sparkline_metric, "gpu");
        menu_bar.sparkline_metric = "none".into();
        menu_bar.normalize();
        assert_eq!(menu_bar.sparkline_metric, "none");
        for legacy in ["auto", "AUTO", "nope", ""] {
            menu_bar.sparkline_metric = legacy.into();
            menu_bar.normalize();
            assert_eq!(
                menu_bar.sparkline_metric, "none",
                "{legacy:?} 应归一为 none"
            );
        }
        let defaults = MenuBarSettings::default();
        assert_eq!(defaults.sparkline_metric, "none");
        assert!(defaults.metric_templates.is_empty());
        assert!(!SPARKLINE_SELECTIONS.contains(&"auto"));
        assert_eq!(SPARKLINE_SELECTIONS[0], "none");
    }

    #[test]
    fn display_unit_style_falls_back_to_automatic() {
        let mut display = DisplaySettings {
            number_unit_style: "imperial".into(),
        };
        display.normalize();
        assert_eq!(display.number_unit_style, "automatic");
    }

    #[test]
    fn panel_tabs_drop_unknown_and_dedupe() {
        let mut order = OrderSettings::default();
        order.order.panel_tabs = vec![
            "token".into(),
            "bogus".into(),
            "clipboard".into(),
            "snip".into(),
            "token".into(),
            "network".into(),
        ];
        order.normalize();
        assert_eq!(order.order.panel_tabs, vec!["token", "network"]);
    }

    #[test]
    fn panel_tabs_default_matches_current_panel() {
        assert_eq!(
            OrderLists::default().panel_tabs,
            vec!["network", "billing", "token", "system"]
        );
    }

    #[test]
    fn smoothing_is_clamped() {
        let mut scroll = ScrollSettings::default();
        scroll.smoothing.speed_gain = 99.0;
        scroll.smoothing.duration = -5;
        scroll.smoothing.min_step = f64::INFINITY;
        scroll.normalize();
        assert_eq!(scroll.smoothing.speed_gain, 10.0);
        assert_eq!(scroll.smoothing.duration, 0);
        assert_eq!(scroll.smoothing.min_step, 0.5);
    }
}
