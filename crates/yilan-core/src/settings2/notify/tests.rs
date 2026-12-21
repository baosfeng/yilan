use super::*;

#[test]
fn eight_events_have_frozen_ids() {
    // M13.5 新增第 8 类 systemAlert（系统指标阈值告警），不是放宽口径：
    // 前 7 个 id 与顺序保持不变，新事件追加在末尾。
    assert_eq!(NotificationEvent::ALL.len(), 8);
    assert_eq!(EVENT_IDS.len(), 8);
    assert_eq!(EVENT_IDS[7], "systemAlert");
    for (event, id) in NotificationEvent::ALL.iter().zip(EVENT_IDS) {
        assert_eq!(event.as_str(), id);
        assert_eq!(NotificationEvent::parse(id), Some(*event));
    }
    assert_eq!(NotificationEvent::parse("unknown"), None);
}

#[test]
fn default_switches_match_contract_table() {
    let on = [
        NotificationEvent::BillingAlert,
        NotificationEvent::BillingWindowReset,
        NotificationEvent::BillingRecovery,
    ];
    for event in NotificationEvent::ALL {
        let config = event.default_config();
        assert_eq!(config.enabled, Some(on.contains(&event)));
        assert_eq!(config.sound.as_deref(), Some("builtin"));
        assert_eq!(config.presentation.as_deref(), Some("bannerSound"));
    }
    assert_eq!(
        NotificationEvent::TransferFinished.default_config().enabled,
        Some(false),
        "M7 已取消互传，传输完成默认关"
    );
}

#[test]
fn five_events_post_system_notifications() {
    // 契约 §5 的 4 类额度 / 传输事件 + M13.5 的系统告警。
    let count = NotificationEvent::ALL
        .iter()
        .filter(|event| event.posts_system_notification())
        .count();
    assert_eq!(count, 5);
    assert!(NotificationEvent::SystemAlert.posts_system_notification());
}

#[test]
fn haptic_defaults_follow_contract() {
    assert_eq!(
        NotificationEvent::SnipCaptured
            .default_config()
            .haptic
            .as_deref(),
        Some("standard")
    );
    assert_eq!(
        NotificationEvent::ClipboardAction
            .default_config()
            .haptic
            .as_deref(),
        Some("standard")
    );
    assert_eq!(
        NotificationEvent::BillingAlert
            .default_config()
            .haptic
            .as_deref(),
        Some("off")
    );
}

#[test]
fn missing_event_and_fields_fall_back_to_defaults() {
    let mut settings = NotifySettings::default();
    settings.events.remove("billingAlert");
    settings.events.insert(
        "snipCaptured".into(),
        EventConfig {
            enabled: Some(true),
            ..EventConfig::default()
        },
    );
    settings.normalize();
    assert!(settings.resolved(NotificationEvent::BillingAlert).enabled);
    let snip = settings.resolved(NotificationEvent::SnipCaptured);
    assert!(snip.enabled);
    assert_eq!(snip.presentation, "bannerSound");
    assert_eq!(snip.haptic, "standard");
}

#[test]
fn invalid_event_values_fall_back() {
    let mut settings = NotifySettings::default();
    settings.events.insert(
        "clipboardAction".into(),
        EventConfig {
            enabled: Some(true),
            sound: Some("airhorn".into()),
            presentation: Some("banner".into()),
            haptic: Some("strong".into()),
        },
    );
    settings.normalize();
    let config = settings.resolved(NotificationEvent::ClipboardAction);
    assert_eq!(config.sound, "builtin");
    assert_eq!(config.haptic, "standard");
    // 非系统通知事件不接受仅系统通知可承载的 banner，回落应用内横幅+声音。
    assert_eq!(config.presentation, "bannerSound");
}

#[test]
fn in_app_volume_is_clamped() {
    let mut settings = NotifySettings {
        in_app_volume: 2.5,
        ..NotifySettings::default()
    };
    settings.normalize();
    assert_eq!(settings.in_app_volume, 1.0);
    settings.in_app_volume = -1.0;
    settings.normalize();
    assert_eq!(settings.in_app_volume, 0.0);
}

#[test]
fn flatten_round_trip_keeps_contract_paths() {
    let settings = NotifySettings::default();
    let value = serde_json::to_value(&settings).unwrap();
    assert_eq!(value["inAppVolume"], 1.0);
    assert_eq!(value["billingAlert"]["enabled"], true);
    let parsed: NotifySettings = serde_json::from_value(value).unwrap();
    assert_eq!(parsed, settings);
}

#[test]
fn sound_keys_default_and_use_camel_case_paths() {
    let settings = NotifySettings::default();
    assert_eq!(settings.builtin_sound, "tink");
    assert_eq!(settings.custom_sound_id, "");
    let value = serde_json::to_value(&settings).unwrap();
    assert_eq!(value["builtinSound"], "tink");
    assert_eq!(value["customSoundId"], "");
    assert!(value.get("builtin_sound").is_none());
    let mut missing: NotifySettings = serde_json::from_value(serde_json::json!({})).unwrap();
    missing.normalize();
    assert_eq!(missing, settings, "缺失音色键时回落默认");
    let parsed: NotifySettings = serde_json::from_value(serde_json::json!({
        "builtinSound": "pop",
        "customSoundId": "click.wav"
    }))
    .unwrap();
    assert_eq!(parsed.builtin_sound, "pop");
    assert_eq!(parsed.custom_sound_id, "click.wav");
}

#[test]
fn sound_keys_normalize_whitelist_and_clear_invalid_custom_id() {
    let mut settings = NotifySettings {
        builtin_sound: "sosumi".into(),
        custom_sound_id: "click.wav".into(),
        ..NotifySettings::default()
    };
    settings.normalize();
    assert_eq!(settings.builtin_sound, "sosumi");
    assert_eq!(
        settings.custom_sound_id, "click.wav",
        "合法自定义文件名保留"
    );

    for (input, expected) in [(" Pop ", "pop"), ("AIRHORN", "tink"), ("", "tink")] {
        settings.builtin_sound = input.into();
        settings.normalize();
        assert_eq!(settings.builtin_sound, expected, "{input:?} 归一化");
    }
    for bad in [
        "../click.wav",
        "sub/click.wav",
        "builtin",
        "note.txt",
        ".hidden.wav",
    ] {
        settings.custom_sound_id = bad.into();
        settings.normalize();
        assert_eq!(settings.custom_sound_id, "", "{bad} 非法应清空");
    }
    settings.custom_sound_id.clear();
    settings.normalize();
    assert_eq!(settings.custom_sound_id, "", "空串保持自动");
}

#[test]
fn resolved_falls_back_to_event_defaults_when_event_missing() {
    let mut settings = NotifySettings::default();
    settings.events.clear();
    settings.normalize();
    for event in NotificationEvent::ALL {
        let defaults = event.default_config();
        let got = settings.resolved(event);
        assert_eq!(
            Some(got.enabled),
            defaults.enabled,
            "{} enabled",
            event.as_str()
        );
        assert_eq!(
            Some(got.sound),
            defaults.sound.as_deref(),
            "{} sound",
            event.as_str()
        );
        assert_eq!(
            Some(got.presentation),
            defaults.presentation.as_deref(),
            "{} presentation",
            event.as_str()
        );
        assert_eq!(
            Some(got.haptic),
            defaults.haptic.as_deref(),
            "{} haptic",
            event.as_str()
        );
    }
    assert!(
        !settings
            .resolved(NotificationEvent::TransferFinished)
            .enabled
    );
}

#[test]
fn explicit_values_override_defaults_and_none_is_kept_for_app_events() {
    let mut settings = NotifySettings::default();
    settings.events.insert(
        "snipCaptured".into(),
        EventConfig {
            enabled: Some(true),
            sound: Some("builtin".into()),
            presentation: Some("none".into()),
            haptic: Some("off".into()),
        },
    );
    settings.normalize();
    let snip = settings.resolved(NotificationEvent::SnipCaptured);
    assert!(snip.enabled);
    assert_eq!(
        snip.presentation, "none",
        "非系统通知事件的 none 归一化保留"
    );
    assert_eq!(snip.haptic, "off", "显式 off 不被默认 standard 覆盖");

    settings.events.insert(
        "snipCaptured".into(),
        EventConfig {
            presentation: Some("banner".into()),
            ..EventConfig::default()
        },
    );
    settings.normalize();
    assert_eq!(
        settings
            .resolved(NotificationEvent::SnipCaptured)
            .presentation,
        "bannerSound",
        "非系统通知事件的 banner 仍归并为 bannerSound"
    );
}

#[test]
fn throttle_rules_allow_first_and_respect_limits() {
    let throttle = NotificationEvent::BillingRecovery.throttle();
    assert!(throttle.allows(None, 1_000, 0));
    assert!(!throttle.allows(Some(0), 60_000, 0));
    assert!(throttle.allows(Some(0), 3_600_000, 0));
    assert!(!throttle.allows(None, 1_000, 4));
    assert_eq!(
        NotificationEvent::BillingAlert.throttle().min_interval,
        60_000
    );
}

#[test]
fn deferred_candidates_are_off_with_throttle() {
    // diskFull / cpuSustainedHigh 已由 systemAlert 覆盖，移出候选表（4 → 2）。
    assert_eq!(DEFERRED_EVENTS.len(), 2);
    assert!(DEFERRED_EVENTS
        .iter()
        .all(|event| event.id != "diskFull" && event.id != "cpuSustainedHigh"));
    for event in DEFERRED_EVENTS {
        assert!(!event.default_enabled);
        assert!(!event.reason.is_empty());
        assert!(event.throttle.max_per_hour > 0);
    }
}

#[test]
fn reset_keeps_defaults_for_eight_events() {
    let mut settings = NotifySettings {
        in_app_volume: 0.2,
        ..NotifySettings::default()
    };
    settings.events.insert(
        "billingAlert".into(),
        EventConfig {
            enabled: Some(false),
            ..EventConfig::default()
        },
    );
    settings.reset_to_defaults();
    assert_eq!(settings, NotifySettings::default());
    assert_eq!(settings.events.len(), 8);
}

#[test]
fn system_alert_defaults_off_and_keeps_thresholds() {
    let settings = NotifySettings::default();
    let resolved = settings.resolved(NotificationEvent::SystemAlert);
    assert!(!resolved.enabled, "系统告警默认关，需要用户显式打开");
    assert_eq!(resolved.sound, "builtin");
    assert_eq!(resolved.presentation, "bannerSound");
    assert_eq!(resolved.haptic, "off");
    assert!(resolved.system_notification);
    assert_eq!(settings.system_alert_rules.cpu.threshold, 90.0);
    assert_eq!(settings.system_alert_rules.cooldown, 300_000);
}

#[test]
fn system_alert_mixes_with_event_map_on_round_trip() {
    // systemAlert 事件对象与 systemAlertRules 是被 flatten 事件 map 与具名字段
    // 分走的两块，序列化 / 反序列化都不能互相吞掉。
    let mut settings = NotifySettings::default();
    settings.events.insert(
        "systemAlert".into(),
        EventConfig {
            enabled: Some(true),
            ..EventConfig::default()
        },
    );
    settings.system_alert_rules.memory.threshold = 77.0;
    let value = serde_json::to_value(&settings).unwrap();
    assert_eq!(value["systemAlert"]["enabled"], true);
    assert_eq!(value["systemAlertRules"]["memory"]["threshold"], 77.0);
    let parsed: NotifySettings = serde_json::from_value(value).unwrap();
    assert_eq!(parsed, settings);
    assert!(parsed.resolved(NotificationEvent::SystemAlert).enabled);
}

#[test]
fn system_alert_throttle_is_a_backstop_not_the_cooldown() {
    // 引擎冷却（system_alert::AlertRule::cooldown_ms）管「同一指标 5 分钟一条」；
    // 通知层节流只兜底洪水：60s 内同键一条、每小时 20 条。
    let throttle = NotificationEvent::SystemAlert.throttle();
    assert_eq!(throttle.min_interval, 60_000);
    assert_eq!(throttle.max_per_hour, 20);
    assert!(throttle.dedupe);
    assert!(throttle.allows(None, 0, 0));
    assert!(!throttle.allows(Some(0), 59_999, 1));
    assert!(throttle.allows(Some(0), 60_000, 1));
}

fn resolved(
    enabled: bool,
    sound: &'static str,
    presentation: &'static str,
    haptic: &'static str,
) -> ResolvedEventConfig {
    ResolvedEventConfig {
        enabled,
        sound,
        presentation,
        haptic,
        system_notification: true,
    }
}

#[test]
fn delivery_plan_covers_four_presentations() {
    // 四种 presentation 各自打开的通道，授权态固定为已授权。
    let banner = delivery_plan(&resolved(true, "builtin", "banner", "off"), true);
    assert!(banner.system_notification);
    assert_eq!(banner.sound, None);
    assert!(!banner.haptic);

    let both = delivery_plan(&resolved(true, "builtin", "bannerSound", "off"), true);
    assert!(both.system_notification);
    assert_eq!(both.sound, Some(SoundKind::Builtin));

    let sound = delivery_plan(&resolved(true, "builtin", "sound", "off"), true);
    assert!(!sound.system_notification, "sound 只发声，不发系统通知");
    assert_eq!(sound.sound, Some(SoundKind::Builtin));

    let none = delivery_plan(&resolved(true, "builtin", "none", "off"), true);
    assert!(none.is_empty(), "none 不弹横幅也不发声");
}

#[test]
fn disabled_event_has_empty_plan_even_when_authorized_and_haptic_on() {
    let plan = delivery_plan(&resolved(false, "builtin", "bannerSound", "standard"), true);
    assert!(plan.is_empty());
    assert!(!plan.system_notification);
    assert_eq!(plan.sound, None);
    assert!(!plan.haptic);
}

#[test]
fn unauthorized_drops_only_system_notification() {
    let plan = delivery_plan(&resolved(true, "builtin", "bannerSound", "standard"), false);
    assert!(!plan.system_notification, "未授权不发系统通知");
    assert_eq!(plan.sound, Some(SoundKind::Builtin), "未授权仍播放音效");
    assert!(plan.haptic, "未授权不影响触觉");

    let banner_only = delivery_plan(&resolved(true, "builtin", "banner", "off"), false);
    assert!(banner_only.is_empty(), "未授权的纯横幅没有可执行的通道");
}

#[test]
fn sound_choice_and_haptic_follow_fields() {
    let custom = delivery_plan(&resolved(true, "custom", "sound", "standard"), false);
    assert_eq!(custom.sound, Some(SoundKind::Custom));
    assert!(custom.haptic, "haptic=standard 触发触觉");
    assert!(!custom.system_notification);

    let off = delivery_plan(&resolved(true, "custom", "sound", "off"), false);
    assert!(!off.haptic);

    // 未知/异常 sound 值不会来自合并层，但防御性按内建处理。
    let fallback = delivery_plan(&resolved(true, "airhorn", "sound", "off"), false);
    assert_eq!(fallback.sound, Some(SoundKind::Builtin));
}

#[test]
fn non_system_event_never_posts_banner() {
    let config = ResolvedEventConfig {
        enabled: true,
        sound: "builtin",
        presentation: "banner",
        haptic: "standard",
        system_notification: false,
    };
    let plan = delivery_plan(&config, true);
    assert!(
        !plan.system_notification,
        "不支持系统通知的事件不投系统通知"
    );
    assert_eq!(plan.sound, None, "banner 不发声");
    assert!(plan.haptic, "触觉仍按 haptic 字段执行");
}
