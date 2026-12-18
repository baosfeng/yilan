//! 额度、Token、系统监控、关于与迁移状态（契约 §2 第 18–25、64–76 行）。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{clamp_f64, clamp_i64, dedupe_trim, one_of, positive_or, Normalize};

/// `token.selectedSource` 白名单：`all` + 七个真实来源 id（与 `TokenSource::ALL` 的 as_str 一致）。
pub const TOKEN_SOURCES: [&str; 8] = [
    "all",
    "dsh",
    "claude-code",
    "codex",
    "opencode",
    "gemini",
    "copilot",
    "openclaw",
];

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct BillingAlerts {
    /// 契约第 2 行（老仓 `billing.alerts.enabled`）。
    pub enabled: bool,
    /// 契约第 23 行：额度恢复提醒（`billing.alerts.reset.enabled`）。
    pub reset: BillingReset,
    /// 契约第 24–25 行：额度回升提醒与最小百分点（`billing.alerts.recovery.*`）。
    pub recovery: BillingRecovery,
    /// `billing.alerts.recovered.<instance>.<kind>` 的扁平行，保留实例维度。
    pub recovered_kinds: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct BillingReset {
    pub enabled: bool,
}

impl Default for BillingReset {
    fn default() -> Self {
        Self { enabled: true }
    }
}

impl Normalize for BillingReset {
    fn normalize(&mut self) {}
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct BillingRecovery {
    pub enabled: bool,
    /// 回升最小百分点，夹紧 1–50。
    pub min_percent: f64,
}

impl Default for BillingRecovery {
    fn default() -> Self {
        Self {
            enabled: true,
            min_percent: 10.0,
        }
    }
}

impl Normalize for BillingRecovery {
    fn normalize(&mut self) {
        self.min_percent = clamp_f64(self.min_percent, 1.0, 50.0, 10.0);
    }
}

impl Default for BillingAlerts {
    fn default() -> Self {
        Self {
            enabled: true,
            reset: BillingReset::default(),
            recovery: BillingRecovery::default(),
            recovered_kinds: Vec::new(),
        }
    }
}

impl Normalize for BillingAlerts {
    fn normalize(&mut self) {
        self.reset.normalize();
        self.recovery.normalize();
        dedupe_trim(&mut self.recovered_kinds);
    }
}

/// 额度实例的最小登记信息；凭据密文不在 settings.json（契约 §2 第 19 行）。
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct BillingInstance {
    pub id: String,
    pub provider: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct BillingSettings {
    pub alerts: BillingAlerts,
    /// `billing.enabled.<instance>`：只影响查询与展示，凭据保留。
    pub enabled: BTreeMap<String, bool>,
    pub instances: Vec<BillingInstance>,
}

impl Normalize for BillingSettings {
    fn normalize(&mut self) {
        self.alerts.normalize();
        self.enabled.retain(|id, _| !id.trim().is_empty());
        self.instances.retain(|instance| {
            !instance.id.trim().is_empty() && !instance.provider.trim().is_empty()
        });
        for instance in &mut self.instances {
            instance.id = instance.id.trim().to_string();
            instance.provider = instance.provider.trim().to_ascii_lowercase();
        }
        let mut seen: Vec<String> = Vec::new();
        self.instances.retain(|instance| {
            if seen.contains(&instance.id) {
                false
            } else {
                seen.push(instance.id.clone());
                true
            }
        });
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct TokenAutoIndex {
    pub enabled: bool,
    /// 契约第 65 行 + M15 修正：默认取既有 60s 行为（60_000ms），范围 60_000–3_600_000。
    pub interval: i64,
}

impl Default for TokenAutoIndex {
    fn default() -> Self {
        Self {
            enabled: true,
            interval: 60_000,
        }
    }
}

impl Normalize for TokenAutoIndex {
    fn normalize(&mut self) {
        self.interval = clamp_i64(self.interval, 60_000, 3_600_000);
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct TokenSourceSettings {
    pub enabled: bool,
    pub root_path: String,
}

impl Normalize for TokenSourceSettings {
    fn normalize(&mut self) {
        self.root_path = self.root_path.trim().to_string();
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct HarnessSettings {
    pub sessions_root_path: String,
}

impl Normalize for HarnessSettings {
    fn normalize(&mut self) {
        self.sessions_root_path = self.sessions_root_path.trim().to_string();
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct TokenSettings {
    pub auto_index: TokenAutoIndex,
    pub selected_source: String,
    /// `token.source.<id>.{enabled,rootPath}`；M15 修正：四类来源默认都开（缺失条目也按 true）；M16.4 补三源共七类。
    pub source: BTreeMap<String, TokenSourceSettings>,
}

impl Default for TokenSettings {
    fn default() -> Self {
        let source = [
            "dsh",
            "claude-code",
            "codex",
            "opencode",
            "gemini",
            "copilot",
            "openclaw",
        ]
        .into_iter()
        .map(|id| {
            (
                id.to_string(),
                TokenSourceSettings {
                    enabled: true,
                    root_path: String::new(),
                },
            )
        })
        .collect();
        Self {
            auto_index: TokenAutoIndex::default(),
            selected_source: "all".into(),
            source,
        }
    }
}

impl Normalize for TokenSettings {
    fn normalize(&mut self) {
        self.auto_index.normalize();
        one_of(&mut self.selected_source, &TOKEN_SOURCES, "all");
        self.source.retain(|id, _| !id.trim().is_empty());
        let mut normalized = BTreeMap::new();
        for (id, mut source) in std::mem::take(&mut self.source) {
            source.normalize();
            let id = id.trim().to_ascii_lowercase();
            if !id.is_empty() {
                normalized.insert(id, source);
            }
        }
        self.source = normalized;
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct PanelItems {
    pub cpu: bool,
    pub gpu: bool,
    pub memory: bool,
    pub disk: bool,
    /// 契约第 70/71 行共用同一把 `systemMonitor.panel.thermal`。
    pub thermal: bool,
}

impl Default for PanelItems {
    fn default() -> Self {
        Self {
            cpu: true,
            gpu: true,
            memory: true,
            disk: true,
            thermal: true,
        }
    }
}

impl Normalize for PanelItems {
    fn normalize(&mut self) {}
}

/// M16.4 进程级网络历史：开关与采样间隔（systemMonitor.processNet.*）。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ProcessNetSettings {
    /// false 时探针线程不起 nettop、不写历史（systemMonitor.processNet.enabled）。
    pub enabled: bool,
    /// 采样间隔（秒，systemMonitor.processNet.intervalSecs）：默认 5，读时 clamp 3..=60。
    pub interval_secs: i64,
}

impl Default for ProcessNetSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            interval_secs: crate::network_history::PROCESS_NET_DEFAULT_INTERVAL_SECS,
        }
    }
}

impl Normalize for ProcessNetSettings {
    fn normalize(&mut self) {
        self.interval_secs =
            crate::network_history::clamp_process_net_interval_secs(self.interval_secs);
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct SystemMenuBar {
    #[serde(rename = "showsCPU")]
    pub shows_cpu: bool,
}

impl Normalize for SystemMenuBar {
    fn normalize(&mut self) {}
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct SystemMonitorSettings {
    pub panel: PanelItems,
    pub menu_bar: SystemMenuBar,
    /// 契约第 73 行：老仓已判定为死开关（不做），键位保留；单位毫秒，夹紧 500–5000。
    pub sample_interval: i64,
    /// M16.3 历史保留期（天）：默认 7，读时 clamp 7..=30（设置键 systemMonitor.historyRetentionDays）。
    pub history_retention_days: i64,
    /// M16.4 传感器历史采样开关（键 systemMonitor.sensorHistoryEnabled）：默认开；只控制 10s 采样，不影响查询。
    pub sensor_history_enabled: bool,
    /// M16.4 进程级网络历史：开关与采样间隔（设置键 systemMonitor.processNet.*）。
    pub process_net: ProcessNetSettings,
}

impl Default for SystemMonitorSettings {
    fn default() -> Self {
        Self {
            panel: PanelItems::default(),
            menu_bar: SystemMenuBar::default(),
            sample_interval: 1_000,
            history_retention_days: i64::from(crate::metrics::HISTORY_RETENTION_DAYS),
            sensor_history_enabled: true,
            process_net: ProcessNetSettings::default(),
        }
    }
}

impl Normalize for SystemMonitorSettings {
    fn normalize(&mut self) {
        self.sample_interval = clamp_i64(self.sample_interval, 500, 5_000);
        self.history_retention_days = i64::from(crate::metrics::clamp_history_retention_days(
            self.history_retention_days,
        ));
        self.process_net.normalize();
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct UpdateSettings {
    pub auto_install: bool,
    /// 运行态：上次检查更新时间（毫秒）；不参与迁移（契约 §4.3）。
    pub last_check_at: i64,
}

impl Normalize for UpdateSettings {
    fn normalize(&mut self) {
        self.last_check_at = positive_or(self.last_check_at, 0);
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AboutSettings {
    /// 版本信息文件名；只读，不是用户设置（契约第 75 行）。
    pub version_env: String,
}

impl Default for AboutSettings {
    fn default() -> Self {
        Self {
            version_env: "version.env".into(),
        }
    }
}

impl Normalize for AboutSettings {
    fn normalize(&mut self) {
        if self.version_env.trim().is_empty() {
            self.version_env = "version.env".into();
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct MigrationState {
    /// "0" / "1"：老偏好域迁移标记；读到 "1" 即 no-op。
    pub legacy_preferences: String,
    pub from_sqlite: bool,
    pub last_error: Option<String>,
}

impl Default for MigrationState {
    fn default() -> Self {
        Self {
            legacy_preferences: "0".into(),
            from_sqlite: false,
            last_error: None,
        }
    }
}

impl Normalize for MigrationState {
    fn normalize(&mut self) {
        if self.legacy_preferences != "1" {
            self.legacy_preferences = "0".into();
        }
        self.last_error = self
            .last_error
            .as_ref()
            .map(|text| text.trim().to_string())
            .filter(|text| !text.is_empty());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn billing_defaults_follow_contract_rows() {
        let billing = BillingSettings::default();
        assert!(billing.alerts.enabled);
        assert!(billing.alerts.reset.enabled);
        assert!(billing.alerts.recovery.enabled);
        assert_eq!(billing.alerts.recovery.min_percent, 10.0);
    }

    #[test]
    fn recovery_min_percent_is_clamped() {
        let mut billing = BillingSettings::default();
        billing.alerts.recovery.min_percent = 0.0;
        billing.normalize();
        assert_eq!(billing.alerts.recovery.min_percent, 1.0);
        billing.alerts.recovery.min_percent = 99.0;
        billing.normalize();
        assert_eq!(billing.alerts.recovery.min_percent, 50.0);
    }

    #[test]
    fn billing_instances_drop_blank_and_duplicates() {
        let mut billing = BillingSettings {
            instances: vec![
                BillingInstance {
                    id: "a".into(),
                    provider: "Claude".into(),
                },
                BillingInstance {
                    id: "a".into(),
                    provider: "claude".into(),
                },
                BillingInstance {
                    id: " ".into(),
                    provider: "x".into(),
                },
            ],
            ..BillingSettings::default()
        };
        billing.normalize();
        assert_eq!(billing.instances.len(), 1);
        assert_eq!(billing.instances[0].provider, "claude");
    }

    #[test]
    fn token_interval_is_clamped_to_ms_bounds() {
        let mut token = TokenSettings::default();
        token.auto_index.interval = 10;
        token.normalize();
        assert_eq!(token.auto_index.interval, 60_000);
        token.auto_index.interval = 9_999_999;
        token.normalize();
        assert_eq!(token.auto_index.interval, 3_600_000);
    }

    #[test]
    fn token_selected_source_falls_back_to_all() {
        let mut token = TokenSettings {
            selected_source: "gpt5".into(),
            ..TokenSettings::default()
        };
        token.normalize();
        assert_eq!(token.selected_source, "all");
    }

    #[test]
    fn token_selected_source_keeps_all_eight_valid_values() {
        for id in super::TOKEN_SOURCES {
            let mut token = TokenSettings {
                selected_source: id.into(),
                ..TokenSettings::default()
            };
            token.normalize();
            assert_eq!(token.selected_source, id, "{id} 是合法来源，不得被重置");
        }
        for old in ["claude", "opencode-go", ""] {
            let mut token = TokenSettings {
                selected_source: old.into(),
                ..TokenSettings::default()
            };
            token.normalize();
            assert_eq!(token.selected_source, "all", "{old} 不是当前来源 id");
        }
    }

    #[test]
    fn token_default_enables_all_seven_sources() {
        let token = TokenSettings::default();
        for id in [
            "dsh",
            "claude-code",
            "codex",
            "opencode",
            "gemini",
            "copilot",
            "openclaw",
        ] {
            assert!(token.source.get(id).unwrap().enabled, "{id} 默认应启用");
            assert!(token.source.get(id).unwrap().root_path.is_empty());
        }
        assert_eq!(token.source.len(), 7);
    }

    #[test]
    fn token_auto_index_defaults_on_at_60s_and_clamps_both_ends() {
        let mut token = TokenSettings::default();
        assert!(
            token.auto_index.enabled,
            "autoIndex 默认开启（取既有 60s 行为）"
        );
        assert_eq!(token.auto_index.interval, 60_000);
        for (raw, clamped) in [(i64::MIN, 60_000), (-1, 60_000), (i64::MAX, 3_600_000)] {
            token.auto_index.interval = raw;
            token.normalize();
            assert_eq!(token.auto_index.interval, clamped, "raw={raw}");
        }
    }

    #[test]
    fn sample_interval_is_clamped() {
        let mut system = SystemMonitorSettings {
            sample_interval: 1,
            ..SystemMonitorSettings::default()
        };
        system.normalize();
        assert_eq!(system.sample_interval, 500);
        system.sample_interval = 60_000;
        system.normalize();
        assert_eq!(system.sample_interval, 5_000);
    }

    #[test]
    fn history_retention_days_defaults_to_seven_and_is_clamped_to_range() {
        let mut system = SystemMonitorSettings::default();
        assert_eq!(system.history_retention_days, 7);
        assert!(system.sensor_history_enabled, "传感器历史默认开启");
        for (raw, expected) in [
            (i64::MIN, 7),
            (0, 7),
            (7, 7),
            (14, 14),
            (30, 30),
            (31, 30),
            (i64::MAX, 30),
        ] {
            system.history_retention_days = raw;
            system.normalize();
            assert_eq!(system.history_retention_days, expected, "raw={raw}");
        }
    }

    #[test]
    fn process_net_defaults_and_interval_clamp() {
        let mut system = SystemMonitorSettings::default();
        assert!(system.process_net.enabled);
        assert_eq!(system.process_net.interval_secs, 5);
        for (raw, expected) in [
            (i64::MIN, 3),
            (0, 3),
            (3, 3),
            (5, 5),
            (60, 60),
            (61, 60),
            (i64::MAX, 60),
        ] {
            system.process_net.interval_secs = raw;
            system.normalize();
            assert_eq!(system.process_net.interval_secs, expected, "raw={raw}");
        }
    }

    #[test]
    fn migration_marker_only_accepts_zero_or_one() {
        let mut state = MigrationState {
            legacy_preferences: "yes".into(),
            from_sqlite: false,
            last_error: Some("   ".into()),
        };
        state.normalize();
        assert_eq!(state.legacy_preferences, "0");
        assert_eq!(state.last_error, None);

        state.legacy_preferences = "1".into();
        state.normalize();
        assert_eq!(state.legacy_preferences, "1");
    }
}
