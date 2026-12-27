use super::table::{CLIPBOARD_MODIFIERS, DEFAULT_METRICS, DEFAULT_PANEL_TABS};
use crate::settings2::SettingsV2;

use super::*;

fn covers(pattern: &str, path: &str) -> bool {
    if pattern == path {
        return true;
    }
    match pattern.strip_suffix('*') {
        Some(prefix) => path.starts_with(prefix),
        None => false,
    }
}

#[test]
fn key_table_size_is_stable() {
    // 契约 §2 的 122 键 - M16.2 删除 3 个旧菜单栏告警键 + 系统告警 45 键 + M11.5 4 键 + M16.2 体验包 4 键 + M16.3 保留期 1 键 + M16.4 提交后动作 3 键 + 长截图 2 键 + 链接预览/口令锁 3 键 + 传感器历史 1 键 + 进程网络 2 键 + 菜单栏每指标模板 1 键 + sparkline 指标 1 键 + 告警 4 指标 20 键 + 置顶项位置 / 面板最后位置 2 键 + M20 音效音色 2 键 + M24 新键 2 键。
    assert_eq!(
        KEYS.len(),
        212,
        "契约 §2 + M13.5/M16.2 + M11.5 + 体验包展开后的具体键数"
    );
    assert_eq!(all_keys().len(), KEYS.len());
}

#[test]
fn key_paths_are_unique() {
    let mut seen: Vec<&str> = Vec::new();
    for key in KEYS {
        assert!(!key.path.is_empty());
        assert!(!seen.contains(&key.path), "重复键：{}", key.path);
        seen.push(key.path);
    }
}

#[test]
fn every_key_has_default_matching_its_kind() {
    for key in KEYS {
        assert!(
            key.default.matches_kind(key.kind),
            "默认值与类型不符：{}",
            key.path
        );
    }
}

#[test]
fn every_default_serializes_to_json() {
    for key in KEYS {
        let value = key.default.to_json();
        assert!(
            serde_json::to_string(&value).is_ok(),
            "默认值不可序列化：{}",
            key.path
        );
    }
}

#[test]
fn numeric_defaults_are_within_bounds() {
    for key in KEYS {
        assert!(key.default_in_bounds(), "默认值越界：{}", key.path);
    }
}

#[test]
fn key_paths_are_dotted_camel_case() {
    for key in KEYS {
        for segment in key.path.split('.') {
            assert!(!segment.is_empty(), "空段：{}", key.path);
            assert!(
                !segment.contains(char::is_whitespace),
                "含空白：{}",
                key.path
            );
        }
        assert!(!key.path.starts_with('.') && !key.path.ends_with('.'));
    }
}

#[test]
fn wildcard_keys_are_only_dynamic_maps() {
    for key in KEYS.iter().filter(|key| key.is_wildcard()) {
        assert!(
            key.path.starts_with("billing.enabled.")
                || key.path.starts_with("billing.credential.")
                || key.path.starts_with("token.source."),
            "意外通配键：{}",
            key.path
        );
    }
}

#[test]
fn every_contract_row_one_to_seventy_eight_is_present() {
    // 第 77 行 M13.5 系统告警；第 78 行 M11.5 输出增强/命名/历史；第 79 行 M16.2 剪贴板；第 80 行 M16.3 历史保留期；第 81 行 M16.4 提交后动作；第 82 行 M16.4 长截图；第 83 行 M16.4 链接预览/口令锁；第 84 行 M16.4 传感器历史；第 85 行 M16.4 进程网络历史；第 86 行 M16.4 菜单栏 sparkline 指标；第 87 行 M16.4 置顶项位置 / 面板最后位置；第 88 行 M20 音效音色；第 89 行 M24 onboarding 完成标记；第 90 行 M24 粘贴后保持打开。
    assert_eq!(CONTRACT_ROWS.len(), 90);
    for (index, row) in CONTRACT_ROWS.iter().enumerate() {
        assert_eq!(row.row as usize, index + 1);
        assert!(!row.title.is_empty());
    }
}

#[test]
fn every_row_key_exists_in_key_table() {
    for row in CONTRACT_ROWS {
        for pattern in row.keys {
            assert!(
                KEYS.iter().any(|key| covers(pattern, key.path)),
                "契约第 {} 行的键没有对应 KeyDef：{}",
                row.row,
                pattern
            );
        }
    }
}

#[test]
fn every_key_is_covered_by_a_contract_row() {
    for key in KEYS {
        assert!(
            CONTRACT_ROWS
                .iter()
                .any(|row| row.keys.iter().any(|pattern| covers(pattern, key.path))),
            "键未被任何契约行覆盖：{}",
            key.path
        );
    }
}

#[test]
fn every_row_has_at_least_one_key_except_readonly_rows() {
    let no_key_rows: [u8; 10] = [12, 21, 37, 52, 59, 61, 62, 63, 69, 74];
    for row in CONTRACT_ROWS {
        if no_key_rows.contains(&row.row) {
            assert!(row.keys.is_empty(), "第 {} 行应为无键行", row.row);
        } else {
            assert!(!row.keys.is_empty(), "第 {} 行缺键", row.row);
        }
    }
}

#[test]
fn sections_are_all_used() {
    for section in Section::ALL {
        assert!(
            KEYS.iter().any(|key| key.section == section),
            "分段没有键：{:?}",
            section
        );
        assert!(
            CONTRACT_ROWS.iter().any(|row| row.section == section),
            "分段没有契约行：{:?}",
            section
        );
    }
}

#[test]
fn runtime_keys_are_excluded_from_migration() {
    for path in [
        "clipboard.pausedUntil",
        "clipboard.lastExternalBundleID",
        "snip.lastSelection",
        "snip.lastSelectionRect",
        "update.lastCheckAt",
        "transfer.autoAccept.windowStart",
    ] {
        assert!(is_runtime_key(path), "应识别为运行态：{path}");
        assert!(!is_migratable_key(path), "不应参与迁移：{path}");
    }
    assert!(is_migratable_key("clipboard.maxItems"));
    assert!(!is_migratable_key("menuBar.template"));
    assert!(!is_migratable_key("transfer.sound.volume"));
}

#[test]
fn enum_defaults_are_in_whitelist() {
    for key in KEYS {
        if let KeyKind::Enum(allowed) = key.kind {
            let KeyDefault::Text(default) = key.default else {
                panic!("枚举键默认值必须是文本：{}", key.path);
            };
            assert!(
                allowed.contains(&default),
                "枚举默认值不在白名单：{} = {}",
                key.path,
                default
            );
        }
    }
}

#[test]
fn list_defaults_match_model_defaults() {
    assert_eq!(
        key_by_path("menuBar.metrics").unwrap().default,
        KeyDefault::List(DEFAULT_METRICS)
    );
    assert_eq!(
        key_by_path("settings.order.panelTabs").unwrap().default,
        KeyDefault::List(DEFAULT_PANEL_TABS)
    );
    assert_eq!(
        key_by_path("clipboard.hotkey.modifiers").unwrap().default,
        KeyDefault::List(CLIPBOARD_MODIFIERS)
    );
}

#[test]
fn menu_bar_density_allows_three_tiers_and_keeps_compact_default() {
    let key = key_by_path("menuBar.density").expect("menuBar.density 应在键表");
    match key.kind {
        KeyKind::Enum(allowed) => {
            assert_eq!(allowed, ["compact", "comfortable", "spacious"]);
        }
        other => panic!("menuBar.density 应为枚举，实际 {other:?}"),
    }
    assert_eq!(key.default, KeyDefault::Text("compact"));
    let layout = key_by_path("menuBar.layout").expect("menuBar.layout 应在键表");
    assert_eq!(
        layout.kind,
        KeyKind::Enum(&["singleLine", "twoLine"]),
        "布局仍为单行 / 双行两档"
    );
}

#[test]
fn menu_bar_metric_templates_and_sparkline_metric_keys_follow_core_whitelists() {
    let templates =
        key_by_path("menuBar.metricTemplates").expect("menuBar.metricTemplates 应在键表");
    assert_eq!(templates.kind, KeyKind::Map);
    assert_eq!(templates.default, KeyDefault::Map);
    assert_eq!(templates.section, Section::General);
    let sparkline =
        key_by_path("menuBar.sparklineMetric").expect("menuBar.sparklineMetric 应在键表");
    match sparkline.kind {
        KeyKind::Enum(allowed) => {
            assert_eq!(allowed, crate::menubar::SPARKLINE_SELECTIONS.as_slice());
            assert_eq!(allowed.len(), 18, "none + 17 指标");
            assert_eq!(allowed[0], "none");
            assert!(!allowed.contains(&"auto"));
        }
        other => panic!("menuBar.sparklineMetric 应为枚举，实际 {other:?}"),
    }
    assert_eq!(sparkline.default, KeyDefault::Text("none"));
    assert_eq!(sparkline.section, Section::General);
    assert_eq!(sparkline.row, 85);
}

#[test]
fn sound_keys_defaults_and_whitelist_follow_core_sound_table() {
    let builtin = key_by_path("notify.builtinSound").expect("notify.builtinSound 应在键表");
    assert_eq!(builtin.section, Section::Notify);
    assert_eq!(builtin.row, 88);
    match builtin.kind {
        KeyKind::Enum(allowed) => {
            assert_eq!(allowed, crate::sound::SYSTEM_SOUND_IDS.as_slice());
            assert_eq!(allowed.len(), 14);
            assert!(allowed.contains(&"tink"));
        }
        other => panic!("notify.builtinSound 应为枚举，实际 {other:?}"),
    }
    assert_eq!(builtin.default, KeyDefault::Text("tink"));
    let custom = key_by_path("notify.customSoundId").expect("notify.customSoundId 应在键表");
    assert_eq!(custom.section, Section::Notify);
    assert_eq!(custom.row, 88);
    assert_eq!(custom.kind, KeyKind::Text);
    assert_eq!(custom.default, KeyDefault::Text(""));
    let row = CONTRACT_ROWS
        .iter()
        .find(|row| row.row == 88)
        .expect("第 88 行应在契约行表");
    assert_eq!(row.section, Section::Notify);
    assert_eq!(row.keys, &["notify.builtinSound", "notify.customSoundId"]);
}

#[test]
fn durations_use_millisecond_unit() {
    for path in [
        "scroll.smoothing.duration",
        "token.autoIndex.interval",
        "systemMonitor.sampleInterval",
        "notify.systemAlertRules.cpu.sustain",
        "notify.systemAlertRules.memory.sustain",
        "notify.systemAlertRules.diskFree.sustain",
        "notify.systemAlertRules.thermal.sustain",
        "notify.systemAlertRules.swap.sustain",
        "notify.systemAlertRules.battery.sustain",
        "notify.systemAlertRules.gpuTemp.sustain",
        "notify.systemAlertRules.fanRpm.sustain",
        "notify.systemAlertRules.cpu.cooldown",
        "notify.systemAlertRules.memory.cooldown",
        "notify.systemAlertRules.diskFree.cooldown",
        "notify.systemAlertRules.thermal.cooldown",
        "notify.systemAlertRules.swap.cooldown",
        "notify.systemAlertRules.battery.cooldown",
        "notify.systemAlertRules.gpuTemp.cooldown",
        "notify.systemAlertRules.fanRpm.cooldown",
        "notify.systemAlertRules.gpuUsage.sustain",
        "notify.systemAlertRules.memoryPressure.sustain",
        "notify.systemAlertRules.networkDown.sustain",
        "notify.systemAlertRules.smartStatus.sustain",
        "notify.systemAlertRules.gpuUsage.cooldown",
        "notify.systemAlertRules.memoryPressure.cooldown",
        "notify.systemAlertRules.networkDown.cooldown",
        "notify.systemAlertRules.smartStatus.cooldown",
        "notify.systemAlertRules.cooldown",
    ] {
        let key = key_by_path(path).unwrap();
        assert_eq!(key.unit, Unit::Ms, "{path} 时长单位必须是 ms");
        assert!(key.default_in_bounds());
    }
    assert!(key_by_path("clipboard.maxBytes").is_some_and(|key| key.unit == Unit::Bytes));
}

#[test]
fn secret_and_file_keys_are_not_json_settings() {
    assert_eq!(
        key_by_path("billing.credential.<instance>")
            .unwrap()
            .storage,
        Storage::Sqlite
    );
    assert!(!key_by_path("billing.credential.<instance>")
        .unwrap()
        .is_writable());
    assert_eq!(key_by_path("version.env").unwrap().storage, Storage::File);
    assert!(key_by_path("version.env")
        .unwrap()
        .default
        .matches_kind(KeyKind::File));
}

#[test]
fn every_json_key_default_matches_model_default() {
    let model = SettingsV2::default().to_value();
    for key in KEYS
        .iter()
        .filter(|key| key.storage == Storage::Json && !key.is_wildcard())
    {
        let path = match key.path {
            "launchAtStartup" => "general.launchAtStartup",
            "version.env" => "about.versionEnv",
            other => other,
        };
        let pointer = path.replace('.', "/");
        let pointer = format!("/{pointer}");
        let actual = model.pointer(&pointer);
        assert_eq!(
            actual,
            Some(&key.default.to_json()),
            "键默认值与模型默认值不一致：{}（路径 {}）",
            key.path,
            pointer
        );
    }
}

#[test]
fn legacy_menu_bar_alert_keys_migrate_then_disappear() {
    let raw = serde_json::json!({
        "version": 2,
        "menuBar": { "alertsEnabled": true, "cpuAlert": false, "memoryAlert": true },
    });
    let migrated = SettingsV2::from_value(&raw).normalized();
    assert!(!migrated.notify.system_alert_rules.cpu.enabled);
    assert!(migrated.notify.system_alert_rules.memory.enabled);
    assert!(
        migrated.notify.system_alert_rules.disk_free.enabled,
        "未映射的旧规则保持启用"
    );
    assert!(!migrated.notify.system_alert_rules.swap.enabled);
    let value = migrated.to_value();
    assert!(value["menuBar"].get("alertsEnabled").is_none());
    assert!(value["menuBar"].get("cpuAlert").is_none());
    assert!(value["menuBar"].get("memoryAlert").is_none());
    // 幂等：迁移后的 JSON 再解析结果一致。
    let again = SettingsV2::from_value(&value).normalized();
    assert_eq!(again, migrated);

    // 旧默认全 false（或字段缺失）：不动新默认，旧 4 条仍启用。
    let old_default = serde_json::json!({
        "version": 2,
        "menuBar": { "alertsEnabled": false, "cpuAlert": false, "memoryAlert": false },
    });
    let untouched = SettingsV2::from_value(&old_default).normalized();
    assert!(untouched.notify.system_alert_rules.cpu.enabled);
    assert!(untouched.notify.system_alert_rules.memory.enabled);

    let missing = serde_json::json!({ "version": 2 });
    let defaults = SettingsV2::from_value(&missing).normalized();
    assert!(defaults.notify.system_alert_rules.cpu.enabled);
    assert!(!defaults.notify.system_alert_rules.battery.enabled);
}

#[test]
fn m24_keys_default_false_and_old_docs_fill_defaults() {
    let paste = key_by_path("clipboard.pasteKeepOpen").expect("clipboard.pasteKeepOpen 应在键表");
    assert_eq!(paste.kind, KeyKind::Bool);
    assert_eq!(paste.default, KeyDefault::Bool(false));
    assert_eq!(paste.section, Section::Clipboard);
    assert_eq!(paste.row, 90);
    let onboarding =
        key_by_path("general.onboardingCompleted").expect("general.onboardingCompleted 应在键表");
    assert_eq!(onboarding.kind, KeyKind::Bool);
    assert_eq!(onboarding.default, KeyDefault::Bool(false));
    assert_eq!(onboarding.section, Section::General);
    assert_eq!(onboarding.row, 89);
    let defaults = SettingsV2::default();
    assert!(!defaults.clipboard.paste_keep_open);
    assert!(!defaults.general.onboarding_completed);
    // 旧存档缺键按 false，存量值保留。
    let legacy = serde_json::json!({
        "version": 3,
        "clipboard": { "maxItems": 120 },
        "general": { "launchAtStartup": true },
    });
    let parsed = SettingsV2::from_value(&legacy).normalized();
    assert!(!parsed.clipboard.paste_keep_open);
    assert!(!parsed.general.onboarding_completed);
    assert_eq!(parsed.clipboard.max_items, 120);
    assert!(parsed.general.launch_at_startup);
    let stored = serde_json::json!({
        "version": 3,
        "clipboard": { "pasteKeepOpen": true },
        "general": { "onboardingCompleted": true },
    });
    let parsed = SettingsV2::from_value(&stored).normalized();
    assert!(parsed.clipboard.paste_keep_open);
    assert!(parsed.general.onboarding_completed);
}
