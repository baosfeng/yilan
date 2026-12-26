use std::collections::BTreeMap;

use crate::settings2::{NotificationEvent, SettingsV2, VERSION};

use super::*;

fn v1_settings() -> serde_json::Value {
    serde_json::json!({
        "menubar": { "enabled": ["cpu", "gpu", "bogus"], "unitCompact": false },
        "clipboard": {
            "captureMode": "on_demand",
            "paused": true,
            "pausedUntil": 1234.5,
            "hotkey": { "modifiers": ["alt", "meta"], "key": "v" },
            "maxItems": 321,
            "retentionDays": 7,
            "maxBytes": 2048,
            "ignoredBundleIDs": ["com.apple.Safari"]
        }
    })
}

fn legacy_input() -> LegacyInput {
    LegacyInput {
        settings: Some(v1_settings()),
        sqlite_rows: vec![
            ("billing.alerts.enabled".into(), "0".into()),
            ("billing.alerts.reset.enabled".into(), "0".into()),
            ("billing.alerts.recovery.enabled".into(), "true".into()),
            ("billing.alerts.recovery.minPercent".into(), "25".into()),
            ("billing.alerts.recovered.claude.weekly".into(), "1".into()),
        ],
        legacy_preferences: BTreeMap::new(),
        traffic_json_present: true,
    }
}

#[test]
fn missing_settings_file_migrates_to_full_defaults() {
    let plan = plan(&LegacyInput::default());
    let defaults = SettingsV2::default();
    assert_eq!(plan.next.clipboard, defaults.clipboard);
    assert_eq!(plan.next.menu_bar, defaults.menu_bar);
    assert_eq!(plan.next.notify, defaults.notify);
    assert_eq!(plan.next.migration.legacy_preferences, "1");
    assert_eq!(plan.next.version, VERSION);
    assert!(!plan.report.no_op);
    assert!(plan.dropped.is_empty());
    assert!(plan.delete_sqlite_keys.is_empty());
}

#[test]
fn m23_show_quick_actions_defaults_true_and_keeps_explicit_false() {
    // v2/v3 缺 snip.afterCapture.showQuickActions → 缺省按 true。
    let missing = plan(&LegacyInput {
        settings: Some(serde_json::json!({
            "version": VERSION,
            "snip": { "afterCapture": { "action": "saveAndCopy" } }
        })),
        ..LegacyInput::default()
    });
    assert!(missing.next.snip.after_capture.show_quick_actions);

    // 用户显式关掉的 false 保留。
    let explicit = plan(&LegacyInput {
        settings: Some(serde_json::json!({
            "version": VERSION,
            "snip": { "afterCapture": { "showQuickActions": false } }
        })),
        ..LegacyInput::default()
    });
    assert!(!explicit.next.snip.after_capture.show_quick_actions);
}

#[test]
fn v1_menubar_is_adopted_and_order_mirrored() {
    let plan = plan(&LegacyInput {
        settings: Some(v1_settings()),
        ..LegacyInput::default()
    });
    assert_eq!(plan.next.menu_bar.metrics, vec!["cpu", "gpu"]);
    assert_eq!(plan.next.menu_bar.unit_style, "full");
    assert_eq!(
        plan.next.settings.order.menu_bar.metrics,
        vec!["cpu", "gpu"]
    );
}

#[test]
fn v1_clipboard_keeps_limits_and_drops_runtime_key() {
    let plan = plan(&LegacyInput {
        settings: Some(v1_settings()),
        ..LegacyInput::default()
    });
    assert_eq!(plan.next.clipboard.max_items, 321);
    assert_eq!(plan.next.clipboard.retention_days, 7);
    assert_eq!(plan.next.clipboard.max_bytes, 2048);
    assert_eq!(plan.next.clipboard.capture_mode, "on_demand");
    assert!(plan.next.clipboard.paused);
    assert!(plan.dropped.contains(&"clipboard.pausedUntil".to_string()));
    assert!(plan
        .report
        .entries
        .iter()
        .any(|entry| entry.key == "clipboard.pausedUntil" && entry.outcome == Outcome::Skipped));
}

#[test]
fn sqlite_billing_rows_are_adopted_and_listed_for_delete() {
    let plan = plan(&legacy_input());
    assert!(!plan.next.billing.alerts.enabled);
    assert!(!plan.next.billing.alerts.reset.enabled);
    assert!(plan.next.billing.alerts.recovery.enabled);
    assert_eq!(plan.next.billing.alerts.recovery.min_percent, 25.0);
    assert_eq!(
        plan.next.billing.alerts.recovered_kinds,
        vec!["claude.weekly"]
    );
    assert_eq!(plan.delete_sqlite_keys.len(), 5);
    assert!(plan
        .delete_sqlite_keys
        .contains(&"billing.alerts.recovery.minPercent".to_string()));
    assert!(plan.next.migration.from_sqlite);
}

#[test]
fn sqlite_min_percent_is_clamped_by_model_normalization() {
    let plan = plan(&LegacyInput {
        sqlite_rows: vec![("billing.alerts.recovery.minPercent".into(), "99".into())],
        ..LegacyInput::default()
    });
    assert_eq!(plan.next.billing.alerts.recovery.min_percent, 50.0);
}

#[test]
fn invalid_sqlite_value_defaults_without_panic() {
    let plan = plan(&LegacyInput {
        sqlite_rows: vec![("billing.alerts.enabled".into(), "maybe".into())],
        ..LegacyInput::default()
    });
    assert!(plan.next.billing.alerts.enabled);
    assert!(plan
        .report
        .entries
        .iter()
        .any(|entry| entry.outcome == Outcome::Defaulted));
    assert_eq!(plan.delete_sqlite_keys.len(), 1);
}

#[test]
fn legacy_preferences_are_adopted_by_whitelist() {
    let mut prefs = BTreeMap::new();
    prefs.insert("launchAtStartup".to_string(), "1".to_string());
    prefs.insert("menuBar.density".to_string(), "comfortable".to_string());
    prefs.insert("clipboard.maxItems".to_string(), "900".to_string());
    prefs.insert("systemMonitor.panel.thermal".to_string(), "0".to_string());
    let plan = plan(&LegacyInput {
        legacy_preferences: prefs,
        ..LegacyInput::default()
    });
    assert!(plan.next.general.launch_at_startup);
    assert_eq!(plan.next.menu_bar.density, "comfortable");
    assert_eq!(plan.next.clipboard.max_items, 900);
    assert!(!plan.next.system_monitor.panel.thermal);
    assert_eq!(plan.next.migration.legacy_preferences, "1");
}

#[test]
fn legacy_preferences_runtime_and_unknown_keys_are_skipped() {
    let mut prefs = BTreeMap::new();
    prefs.insert("clipboard.pausedUntil".to_string(), "99".to_string());
    prefs.insert(
        "clipboard.lastExternalBundleID".to_string(),
        "x".to_string(),
    );
    prefs.insert("snip.lastSelectionScreen".to_string(), "2".to_string());
    prefs.insert("unknown.legacy.key".to_string(), "1".to_string());
    prefs.insert("menuBar.template".to_string(), "minimal".to_string());
    let plan = plan(&LegacyInput {
        legacy_preferences: prefs,
        ..LegacyInput::default()
    });
    assert!(plan
        .report
        .entries
        .iter()
        .all(|entry| entry.outcome == Outcome::Skipped));
    assert!(plan.dropped.contains(&"clipboard.pausedUntil".to_string()));
    assert!(plan
        .dropped
        .iter()
        .any(|key| key.starts_with("snip.lastSelection")));
    assert_eq!(plan.next.menu_bar.template, "default");
}

#[test]
fn invalid_legacy_preference_value_falls_back_to_default() {
    let mut prefs = BTreeMap::new();
    prefs.insert("clipboard.maxItems".to_string(), "not-a-number".to_string());
    let plan = plan(&LegacyInput {
        legacy_preferences: prefs,
        ..LegacyInput::default()
    });
    assert_eq!(plan.next.clipboard.max_items, 500);
    assert!(plan
        .report
        .entries
        .iter()
        .any(|entry| entry.outcome == Outcome::Defaulted));
}

#[test]
fn same_input_twice_yields_identical_plan() {
    let input = legacy_input();
    assert_eq!(plan(&input), plan(&input));
}

#[test]
fn second_migration_is_no_op() {
    let first = plan(&legacy_input());
    let second = plan(&LegacyInput {
        settings: Some(first.next.to_value()),
        sqlite_rows: legacy_input().sqlite_rows,
        ..LegacyInput::default()
    });
    assert!(second.report.no_op);
    assert_eq!(second.next, first.next);
    assert!(second.report.entries.is_empty());
    assert!(second.delete_sqlite_keys.is_empty());
    assert!(second.dropped.is_empty());
}

#[test]
fn v2_without_marker_still_runs_preference_migration() {
    let mut current = SettingsV2::default();
    current.clipboard.max_items = 42;
    let mut prefs = BTreeMap::new();
    prefs.insert("menuBar.density".to_string(), "comfortable".to_string());
    let plan = plan(&LegacyInput {
        settings: Some(current.to_value()),
        legacy_preferences: prefs,
        ..LegacyInput::default()
    });
    assert!(!plan.report.no_op);
    assert_eq!(plan.next.clipboard.max_items, 42);
    assert_eq!(plan.next.menu_bar.density, "comfortable");
}

#[test]
fn traffic_json_is_reported_but_not_migrated() {
    let plan = plan(&LegacyInput {
        traffic_json_present: true,
        ..LegacyInput::default()
    });
    let entry = plan
        .report
        .entries
        .iter()
        .find(|entry| entry.key == "traffic.json")
        .unwrap();
    assert_eq!(entry.outcome, Outcome::Skipped);
    assert!(!plan
        .delete_sqlite_keys
        .iter()
        .any(|key| key.contains("traffic")));
}

#[test]
fn report_is_deterministic_and_uses_sorted_sqlite_rows() {
    let mut reversed = legacy_input();
    reversed.sqlite_rows.reverse();
    let left = plan(&legacy_input());
    let right = plan(&reversed);
    assert_eq!(left, right);
}

#[test]
fn notify_event_defaults_survive_migration() {
    let plan = plan(&legacy_input());
    let config = plan.next.notify.resolved(NotificationEvent::BillingAlert);
    assert!(config.enabled);
    assert_eq!(config.sound, "builtin");
}

#[test]
fn v1_unknown_sections_are_reported_skipped() {
    let plan = plan(&LegacyInput {
        settings: Some(serde_json::json!({
            "menubar": { "enabled": ["cpu"] },
            "futureSection": { "x": 1 }
        })),
        ..LegacyInput::default()
    });
    assert!(plan
        .report
        .entries
        .iter()
        .any(|entry| entry.key == "futureSection" && entry.outcome == Outcome::Skipped));
}
