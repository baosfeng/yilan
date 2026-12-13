//! 提醒：偏好键读取、每轮评估、状态落盘与通知投递。
//!
//! 触发与去重全部由 `yilan_core::billing::alert::evaluate_balance` 决定；
//! 本模块只负责「把状态喂进去、把新状态写回 SQLite、把事件交给系统通知」。

use super::notify;
use super::{
    BillingState, KEY_ALERTS, KEY_RECOVERED_PREFIX, KEY_RECOVERY, KEY_RECOVERY_MIN, KEY_RESET,
};
use std::collections::HashMap;
use std::sync::Arc;

use tauri::Manager;

use yilan_core::billing::{
    evaluate_balance, AlertOptions, AlertState, Balance, BalanceObservation, WindowKind,
    DEFAULT_RECOVERY_COOLDOWN_SECS,
};
use yilan_core::settings2::SettingsV2;
use yilan_store::billing::InstanceRecord;
use yilan_store::Store;

use crate::settings::SettingsStore;

use super::view::AlertPrefs;

impl BillingState {
    // ---- 提醒 ----

    fn alert_options(&self, instance_id: &str) -> AlertOptions {
        // M8：偏好唯一真源是 settings.json v2；SQLite 只作迁移前的兜底读。
        if let Some(settings) = self.app.try_state::<Arc<SettingsStore>>() {
            return alert_options_from_settings(&settings.current(), instance_id);
        }
        let Some(store) = self.store.as_deref() else {
            return AlertOptions::default();
        };
        let low = flag(store, KEY_ALERTS, true);
        let recovered = flag(store, KEY_RESET, true);
        let recovery = flag(store, KEY_RECOVERY, true);
        let min = number(store, KEY_RECOVERY_MIN, 10.0).clamp(1.0, 50.0);
        let prefix = format!("{KEY_RECOVERED_PREFIX}{instance_id}.");
        let entries = store.settings_with_prefix(&prefix).unwrap_or_default();
        // 缺键 = 通知；存在显式键时只保留值为 true 的窗口种类。
        let recovered_kinds = if entries.is_empty() {
            None
        } else {
            Some(
                entries
                    .iter()
                    .filter(|(_, value)| value == "true")
                    .filter_map(|(key, _)| window_kind(&key[prefix.len()..]))
                    .collect::<Vec<_>>(),
            )
        };
        AlertOptions {
            notify_exhausted: low,
            notify_thresholds: low,
            notify_recovered: recovered,
            notify_recovery: recovery,
            recovery_min_percent: min,
            recovery_cooldown_secs: DEFAULT_RECOVERY_COOLDOWN_SECS,
            recovered_kinds,
            utc_offset_secs: yilan_platform::clock::utc_offset_secs() as i32,
        }
    }

    /// 评估提醒：状态先落盘（跨启动去重），再投递通知。
    pub(crate) fn evaluate_alerts(&self, record: &InstanceRecord, balance: &Balance, now: i64) {
        let Some(store) = self.store.as_deref() else {
            return;
        };
        if self.is_paused() {
            return;
        }
        let prefix = format!("{}.", record.instance_id);
        let mut states: HashMap<String, AlertState> = HashMap::new();
        for stored in store.alert_states(&record.instance_id).unwrap_or_default() {
            let state = serde_json::from_str(&stored.state_json).unwrap_or_default();
            states.insert(format!("{prefix}{}", stored.resource_id), state);
        }
        let options = self.alert_options(&record.instance_id);
        let observation = BalanceObservation {
            instance_id: &record.instance_id,
            provider_title: &record.title,
            balance,
            now_ms: now,
        };
        let decision = evaluate_balance(&observation, &states, &options);
        for (key, state) in &decision.states {
            let Some(resource) = key.strip_prefix(&prefix) else {
                continue;
            };
            let json = match serde_json::to_string(state) {
                Ok(json) => json,
                Err(err) => {
                    eprintln!("yilan: 提醒状态序列化失败 {err}");
                    continue;
                }
            };
            if let Err(err) = store.save_alert_state(&record.instance_id, resource, &json, now) {
                eprintln!("yilan: 提醒状态落盘失败 {err}");
            }
        }
        notify::deliver(&self.app, &decision.events);
    }

    pub fn alert_prefs(&self) -> AlertPrefs {
        if let Some(settings) = self.app.try_state::<Arc<SettingsStore>>() {
            return alert_prefs_from_settings(&settings.current());
        }
        let Some(store) = self.store.as_deref() else {
            return AlertPrefs::default();
        };
        let low = flag(store, KEY_ALERTS, true);
        AlertPrefs {
            exhausted: low,
            low,
            recovered: flag(store, KEY_RESET, true),
            recovery: flag(store, KEY_RECOVERY, true),
            recovery_min_percent: number(store, KEY_RECOVERY_MIN, 10.0).clamp(1.0, 50.0),
        }
    }

    pub fn set_alert_prefs(&self, prefs: &AlertPrefs) -> AlertPrefs {
        // 写也走 v2：先落盘成功才生效，失败保持旧值（M5 前端签名不变）。
        if let Some(settings) = self.app.try_state::<Arc<SettingsStore>>() {
            let min = prefs.recovery_min_percent.clamp(1.0, 50.0);
            let patch = serde_json::json!({
                "billing": {
                    "alerts": {
                        "enabled": prefs.exhausted,
                        "reset": { "enabled": prefs.recovered },
                        "recovery": { "enabled": prefs.recovery, "minPercent": min },
                    }
                }
            });
            if let Err(err) = settings.patch(&patch) {
                eprintln!("yilan: 保存提醒偏好失败 {err}");
            }
            return self.alert_prefs();
        }
        let Some(store) = self.store.as_deref() else {
            return self.alert_prefs();
        };
        // 用尽与偏低共用一把开关（契约「开关只有三把」），以 exhausted 为准。
        let min = prefs.recovery_min_percent.clamp(1.0, 50.0);
        for (key, value) in [
            (KEY_ALERTS, prefs.exhausted.to_string()),
            (KEY_RESET, prefs.recovered.to_string()),
            (KEY_RECOVERY, prefs.recovery.to_string()),
            (KEY_RECOVERY_MIN, min.to_string()),
        ] {
            if let Err(err) = store.setting_set(key, &value) {
                eprintln!("yilan: 保存提醒偏好失败 {err}");
            }
        }
        self.alert_prefs()
    }
}

/// v2 偏好 -> 提醒选项；`recoveredKinds` 按「实例.窗口种类」存，过滤本实例。
fn alert_options_from_settings(settings: &SettingsV2, instance_id: &str) -> AlertOptions {
    let alerts = &settings.billing.alerts;
    let prefix = format!("{instance_id}.");
    let kinds: Vec<WindowKind> = alerts
        .recovered_kinds
        .iter()
        .filter_map(|entry| entry.strip_prefix(&prefix).and_then(window_kind))
        .collect();
    // 空 = 该实例没有显式白名单，按「全部窗口种类都提醒」处理（M5 口径）。
    let recovered_kinds = if kinds.is_empty() { None } else { Some(kinds) };
    AlertOptions {
        notify_exhausted: alerts.enabled,
        notify_thresholds: alerts.enabled,
        notify_recovered: alerts.reset.enabled,
        notify_recovery: alerts.recovery.enabled,
        recovery_min_percent: alerts.recovery.min_percent.clamp(1.0, 50.0),
        recovery_cooldown_secs: DEFAULT_RECOVERY_COOLDOWN_SECS,
        recovered_kinds,
        utc_offset_secs: yilan_platform::clock::utc_offset_secs() as i32,
    }
}

fn alert_prefs_from_settings(settings: &SettingsV2) -> AlertPrefs {
    let alerts = &settings.billing.alerts;
    AlertPrefs {
        exhausted: alerts.enabled,
        low: alerts.enabled,
        recovered: alerts.reset.enabled,
        recovery: alerts.recovery.enabled,
        recovery_min_percent: alerts.recovery.min_percent.clamp(1.0, 50.0),
    }
}

pub(crate) fn flag(store: &Store, key: &str, default: bool) -> bool {
    match store.setting_get(key).ok().flatten() {
        Some(value) => value == "true" || value == "1",
        None => default,
    }
}

pub(crate) fn number(store: &Store, key: &str, default: f64) -> f64 {
    store
        .setting_get(key)
        .ok()
        .flatten()
        .and_then(|value| value.trim().parse::<f64>().ok())
        .filter(|value| value.is_finite())
        .unwrap_or(default)
}

pub(crate) fn window_kind(text: &str) -> Option<WindowKind> {
    match text {
        "session" => Some(WindowKind::Session),
        "daily" => Some(WindowKind::Daily),
        "weekly" => Some(WindowKind::Weekly),
        "monthly" => Some(WindowKind::Monthly),
        "custom" => Some(WindowKind::Custom),
        _ => None,
    }
}
