use super::*;

fn engine(metric: AlertMetric, threshold: f64, sustain_ms: u64, cooldown_ms: u64) -> AlertEngine {
    AlertEngine::new(vec![AlertRule::new(
        metric,
        threshold,
        sustain_ms,
        cooldown_ms,
    )])
}

fn cpu(value: f64) -> Reading {
    Reading {
        cpu_percent: Some(value),
        ..Reading::default()
    }
}

fn swap(value: f64) -> Reading {
    Reading {
        swap_percent: Some(value),
        ..Reading::default()
    }
}

/// 4 个新指标共用的生命周期：不触发 → 持续越线触发 → 闩锁 / 冷却内不重复 → 回落恢复 → 冷却满后再次越线再触发。
fn assert_lifecycle(rule: AlertRule, normal: Reading, breach: Reading, recovered: Reading) {
    let mut engine = AlertEngine::new(vec![rule]);
    assert!(engine.update(&normal, 0).is_empty(), "不越线不触发");
    assert!(engine.update(&breach, 1_000).is_empty(), "未满持续时长");
    assert!(engine.update(&breach, 2_000).is_empty(), "未满持续时长");
    let fired = engine.update(&breach, 3_000);
    assert_eq!(fired.len(), 1, "满 sustain 触发一次");
    assert_eq!(fired[0].kind, AlertKind::Triggered);
    assert_eq!(fired[0].metric, rule.metric);
    assert!(engine.update(&breach, 4_000).is_empty(), "闩锁期间不重复");
    let restored = engine.update(&recovered, 5_000);
    assert_eq!(restored.len(), 1);
    assert_eq!(restored[0].kind, AlertKind::Recovered);
    assert!(engine.update(&breach, 6_000).is_empty(), "重新计时");
    assert!(engine.update(&breach, 7_000).is_empty());
    assert!(engine.update(&breach, 8_000).is_empty(), "持续满但冷却未满");
    for second in 9..=12 {
        assert!(
            engine.update(&breach, second * 1_000).is_empty(),
            "冷却内不重复"
        );
    }
    let again = engine.update(&breach, 13_000);
    assert_eq!(again.len(), 1, "冷却满后再次越线再触发");
    assert_eq!(again[0].kind, AlertKind::Triggered);
}

#[test]
fn gpu_usage_lifecycle_fires_recovers_and_retriggers() {
    let rule = AlertRule::new(AlertMetric::GpuUsage, 90.0, 2_000, 10_000).with_recover(5.0);
    let usage = |value: f64| Reading {
        gpu_usage_percent: Some(value),
        ..Reading::default()
    };
    assert_lifecycle(rule, usage(20.0), usage(95.0), usage(50.0));
}

#[test]
fn memory_pressure_lifecycle_fires_recovers_and_retriggers() {
    let rule = AlertRule::new(AlertMetric::MemoryPressure, 80.0, 2_000, 10_000).with_recover(5.0);
    let pressure = |value: f64| Reading {
        memory_pressure_percent: Some(value),
        ..Reading::default()
    };
    assert_lifecycle(rule, pressure(20.0), pressure(85.0), pressure(50.0));
}

#[test]
fn network_down_lifecycle_fires_recovers_and_retriggers() {
    let rule = AlertRule::new(AlertMetric::NetworkDown, 1.0, 2_000, 10_000);
    let net = |down: bool| Reading {
        network_down: Some(down),
        ..Reading::default()
    };
    assert_lifecycle(rule, net(false), net(true), net(false));
}

#[test]
fn smart_status_lifecycle_fires_recovers_and_retriggers() {
    let rule = AlertRule::new(AlertMetric::SmartStatus, 1.0, 2_000, 10_000);
    let smart = |status: crate::SmartStatus| Reading {
        smart_status: Some(status),
        ..Reading::default()
    };
    assert_lifecycle(
        rule,
        smart(crate::SmartStatus::Verified),
        smart(crate::SmartStatus::Failing),
        smart(crate::SmartStatus::Verified),
    );
}

#[test]
fn new_metrics_missing_readings_never_fire() {
    let mut engine = AlertEngine::new(vec![
        AlertRule::new(AlertMetric::GpuUsage, 10.0, 0, 0),
        AlertRule::new(AlertMetric::MemoryPressure, 10.0, 0, 0),
        AlertRule::new(AlertMetric::NetworkDown, 0.5, 0, 0),
        AlertRule::new(AlertMetric::SmartStatus, 0.5, 0, 0),
    ]);
    let unknown = Reading {
        smart_status: Some(crate::SmartStatus::Unknown),
        ..Reading::default()
    };
    let unsupported = Reading {
        smart_status: Some(crate::SmartStatus::Unsupported),
        ..Reading::default()
    };
    for step in 0..3 {
        assert!(engine.update(&Reading::default(), step * 1_000).is_empty());
        assert!(engine.update(&unknown, step * 1_000).is_empty());
        assert!(engine.update(&unsupported, step * 1_000).is_empty());
    }
    // 缺读数的 value 一律 None（不是 0）。
    let missing = Reading::default();
    for metric in [
        AlertMetric::GpuUsage,
        AlertMetric::MemoryPressure,
        AlertMetric::NetworkDown,
    ] {
        assert_eq!(missing.value(metric), None);
    }
    assert_eq!(
        Reading::default()
            .with_smart_status(Some(crate::SmartStatus::Unknown))
            .value(AlertMetric::SmartStatus),
        None
    );
    assert_eq!(
        Reading::default()
            .with_smart_status(Some(crate::SmartStatus::Unsupported))
            .value(AlertMetric::SmartStatus),
        None
    );
}

#[test]
fn binary_readings_map_to_zero_or_one() {
    let up = Reading::default().with_network_down(Some(false));
    let down = Reading::default().with_network_down(Some(true));
    assert_eq!(up.value(AlertMetric::NetworkDown), Some(0.0));
    assert_eq!(down.value(AlertMetric::NetworkDown), Some(1.0));
    let verified = Reading::default().with_smart_status(Some(crate::SmartStatus::Verified));
    let failing = Reading::default().with_smart_status(Some(crate::SmartStatus::Failing));
    assert_eq!(verified.value(AlertMetric::SmartStatus), Some(0.0));
    assert_eq!(failing.value(AlertMetric::SmartStatus), Some(1.0));
}

#[test]
fn breach_below_sustain_does_not_fire() {
    let mut engine = engine(AlertMetric::Cpu, 90.0, 10_000, 300_000);
    for step in 0..10 {
        assert!(
            engine.update(&cpu(95.0), step * 1_000).is_empty(),
            "第 {step} 秒不应触发"
        );
    }
}

#[test]
fn fires_once_when_sustain_elapsed() {
    let mut engine = engine(AlertMetric::Cpu, 90.0, 10_000, 300_000);
    let mut hits = Vec::new();
    for step in 0..=10 {
        hits.extend(engine.update(&cpu(95.0), step * 1_000));
    }
    assert_eq!(hits.len(), 1, "满 10 秒只触发一次");
    assert_eq!(hits[0].metric, AlertMetric::Cpu);
    assert_eq!(hits[0].value, 95.0);
    assert_eq!(hits[0].threshold, 90.0);
    assert_eq!(hits[0].kind, AlertKind::Triggered);
    // 继续越线不再重复
    for step in 11..30 {
        assert!(engine.update(&cpu(96.0), step * 1_000).is_empty());
    }
}

#[test]
fn streak_restarts_when_value_drops_below_threshold() {
    let mut engine = engine(AlertMetric::Cpu, 90.0, 10_000, 0);
    for step in 0..6 {
        engine.update(&cpu(95.0), step * 1_000);
    }
    assert!(engine.update(&cpu(40.0), 6_000).is_empty());
    // 重新计时：恢复后的第 10 秒（17_000）才够满 10 秒
    for step in 7..17 {
        assert!(
            engine.update(&cpu(95.0), step * 1_000).is_empty(),
            "{step} 秒还不该触发"
        );
    }
    let hits = engine.update(&cpu(95.0), 17_000);
    assert_eq!(hits.len(), 1, "中间恢复过，必须重新数满 10 秒");
}

#[test]
fn cooldown_blocks_retrigger_within_window() {
    let mut engine = engine(AlertMetric::Cpu, 90.0, 1_000, 60_000);
    assert_eq!(engine.update(&cpu(95.0), 0).len(), 0);
    assert_eq!(engine.update(&cpu(95.0), 1_000).len(), 1, "满持续时长触发");
    // 恢复后立刻再次越线：持续时长已满，但冷却期未过
    let recovered = engine.update(&cpu(10.0), 2_000);
    assert_eq!(recovered.len(), 1, "回落后发恢复通知");
    assert_eq!(recovered[0].kind, AlertKind::Recovered);
    // 冷却期内一直越线：每帧都不该重复（节拍 1s，不触发断档重置）
    for step in 3..60 {
        assert!(
            engine.update(&cpu(95.0), step * 1_000).is_empty(),
            "冷却期第 {step} 秒不应重复"
        );
    }
    // 上次触发在 1_000，60 秒冷却期满（61_000）后再次越线才触发
    let hits = engine.update(&cpu(95.0), 61_000);
    assert_eq!(hits.len(), 1, "冷却期满且恢复过，允许再触发");
    assert_eq!(hits[0].kind, AlertKind::Triggered);
}

#[test]
fn recovery_allows_retrigger_after_cooldown() {
    let mut engine = engine(AlertMetric::Cpu, 90.0, 0, 5_000);
    assert_eq!(engine.update(&cpu(95.0), 0).len(), 1);
    let recovery = engine.update(&cpu(20.0), 1_000);
    assert_eq!(recovery.len(), 1, "恢复发一条 Recovered");
    assert_eq!(recovery[0].kind, AlertKind::Recovered);
    for step in 2..=5 {
        assert!(engine.update(&cpu(20.0), step * 1_000).is_empty());
    }
    assert_eq!(
        engine.update(&cpu(95.0), 6_000).len(),
        1,
        "冷却期满后重新越线触发"
    );
    assert!(
        engine.update(&cpu(95.0), 7_000).is_empty(),
        "同一次越线不重复"
    );
}

#[test]
fn empty_reading_never_fires() {
    let mut engine = AlertEngine::new(
        AlertMetric::ALL
            .iter()
            .map(|metric| AlertRule::new(*metric, 50.0, 0, 0))
            .collect(),
    );
    for step in 0..5 {
        assert!(engine.update(&Reading::default(), step * 1_000).is_empty());
    }
}

#[test]
fn missing_data_keeps_latch_but_stops_streak() {
    let mut engine = engine(AlertMetric::Thermal, 95.0, 0, 0);
    let hot = Reading {
        thermal_celsius: Some(99.0),
        ..Reading::default()
    };
    assert_eq!(engine.update(&hot, 0).len(), 1);
    // 传感器掉线：不算恢复
    for step in 1..5 {
        assert!(engine.update(&Reading::default(), step * 1_000).is_empty());
    }
    assert!(
        engine.update(&hot, 9_000).is_empty(),
        "掉线期间没恢复过，不应重新触发"
    );
    // 真正回到阈值内才解锁，并发恢复通知
    let cool = Reading {
        thermal_celsius: Some(60.0),
        ..Reading::default()
    };
    let recovery = engine.update(&cool, 10_000);
    assert_eq!(recovery.len(), 1);
    assert_eq!(recovery[0].kind, AlertKind::Recovered);
    let again = engine.update(&hot, 11_000);
    assert_eq!(again.len(), 1);
    assert_eq!(again[0].kind, AlertKind::Triggered);
}

#[test]
fn sample_gap_breaks_the_streak() {
    let mut engine = engine(AlertMetric::Cpu, 90.0, 10_000, 300_000);
    assert!(engine.update(&cpu(95.0), 0).is_empty());
    // 休眠 1 小时后唤醒：不能把睡眠时间算成「持续越线」
    assert!(engine.update(&cpu(95.0), 3_600_000).is_empty());
    assert!(engine.update(&cpu(95.0), 3_601_000).is_empty(), "重新计时");
    let mut hits = 0;
    for step in 2..=11 {
        hits += engine.update(&cpu(95.0), 3_600_000 + step * 1_000).len();
    }
    assert_eq!(hits, 1, "唤醒后重新数满 10 秒才触发，且只触发一次");
}

#[test]
fn disk_rule_fires_below_threshold_only() {
    let mut engine = engine(AlertMetric::DiskFree, 10.0, 0, 0);
    let disk = |free: f64| Reading {
        disk_free_percent: Some(free),
        ..Reading::default()
    };
    assert!(engine.update(&disk(42.0), 0).is_empty(), "剩余充足不触发");
    assert_eq!(
        engine.update(&disk(9.5), 1_000).len(),
        1,
        "剩余低于阈值触发"
    );
    assert_eq!(engine.update(&disk(10.0), 2_000).len(), 0, "闩锁期间不重复");
    let recovery = engine.update(&disk(20.0), 3_000);
    assert_eq!(recovery.len(), 1);
    assert_eq!(recovery[0].kind, AlertKind::Recovered);
}

#[test]
fn swap_hysteresis_holds_latch_until_recovery_band_crossed() {
    let rule = AlertRule::new(AlertMetric::Swap, 80.0, 2_000, 10_000).with_recover(5.0);
    let mut engine = AlertEngine::new(vec![rule]);
    let mut hits = Vec::new();
    // 不触发 → 连续越线 → 满持续触发
    hits.extend(engine.update(&swap(70.0), 0));
    hits.extend(engine.update(&swap(85.0), 1_000));
    hits.extend(engine.update(&swap(85.0), 2_000));
    hits.extend(engine.update(&swap(85.0), 3_000));
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].kind, AlertKind::Triggered);
    // 回差带 [75, 80)：未恢复，保持闩锁，不重复触发
    assert!(engine.update(&swap(82.0), 4_000).is_empty());
    assert!(engine.update(&swap(78.0), 5_000).is_empty());
    assert!(engine.update(&swap(85.0), 6_000).is_empty());
    // 跌破 75 才恢复
    let recovery = engine.update(&swap(74.0), 7_000);
    assert_eq!(recovery.len(), 1);
    assert_eq!(recovery[0].kind, AlertKind::Recovered);
    assert_eq!(recovery[0].value, 74.0);
    // 再次越线：先数满 2s；触发在 3_000，冷却 10s（13_000 满）后才允许触发
    assert!(engine.update(&swap(85.0), 8_000).is_empty());
    assert!(engine.update(&swap(85.0), 9_000).is_empty());
    assert!(
        engine.update(&swap(85.0), 10_000).is_empty(),
        "持续满但冷却未满"
    );
    assert!(engine.update(&swap(85.0), 11_000).is_empty());
    assert!(engine.update(&swap(85.0), 12_000).is_empty());
    let again = engine.update(&swap(85.0), 13_000);
    assert_eq!(again.len(), 1);
    assert_eq!(again[0].kind, AlertKind::Triggered);
}

#[test]
fn battery_low_triggers_and_recovers_above_hysteresis() {
    let rule = AlertRule::new(AlertMetric::Battery, 20.0, 0, 0).with_recover(5.0);
    let mut engine = AlertEngine::new(vec![rule]);
    let battery = |percent: f64| Reading {
        battery_percent: Some(percent),
        ..Reading::default()
    };
    assert!(engine.update(&battery(30.0), 0).is_empty());
    let fire = engine.update(&battery(19.0), 1_000);
    assert_eq!(fire.len(), 1);
    assert_eq!(fire[0].kind, AlertKind::Triggered);
    assert!(
        engine.update(&battery(15.0), 2_000).is_empty(),
        "闩锁期间不重复"
    );
    // 回到阈值上方但未超过 25：回差带内，不恢复
    assert!(engine.update(&battery(22.0), 3_000).is_empty());
    assert!(
        engine.update(&battery(18.0), 4_000).is_empty(),
        "回摆仍闩锁"
    );
    let recovery = engine.update(&battery(26.0), 5_000);
    assert_eq!(recovery.len(), 1);
    assert_eq!(recovery[0].kind, AlertKind::Recovered);
    let again = engine.update(&battery(19.0), 6_000);
    assert_eq!(again.len(), 1, "恢复后可再触发");
}

#[test]
fn disabled_and_fan_rules_obey_enabled_flag() {
    let mut engine = AlertEngine::new(vec![
        AlertRule::new(AlertMetric::Cpu, 90.0, 0, 0).with_enabled(false),
        AlertRule::new(AlertMetric::FanRpm, 100.0, 0, 0),
    ]);
    let reading = Reading {
        cpu_percent: Some(99.0),
        fan_rpm: Some(0.0),
        ..Reading::default()
    };
    let hits = engine.update(&reading, 0);
    assert_eq!(hits.len(), 1, "停用规则不触发，启用的风扇规则触发");
    assert_eq!(hits[0].metric, AlertMetric::FanRpm);
    assert_eq!(hits[0].kind, AlertKind::Triggered);
}

#[test]
fn reading_from_snapshot_converts_and_keeps_missing_as_none() {
    let snapshot = crate::MetricsSnapshot {
        cpu: 0.42,
        mem_used: 30,
        mem_total: 40,
        disk: Some(crate::DiskStats {
            used: 950,
            total: 1_000,
            ..crate::DiskStats::default()
        }),
        memory: crate::MemoryBreakdown {
            swap_used_bytes: Some(1_500),
            swap_total_bytes: Some(2_000),
            pressure_percent: Some(38.0),
            ..crate::MemoryBreakdown::default()
        },
        gpu: Some(crate::GpuStats {
            usage: 0.5,
            ..crate::GpuStats::default()
        }),
        battery: Some(crate::BatteryStats {
            percent: 17,
            charging: false,
            on_ac: false,
            ..Default::default()
        }),
        sensors: Some(crate::SensorSnapshot {
            sampled_at_ms: 0,
            sensors: vec![
                crate::SensorReading {
                    key: "GPU temp".into(),
                    name: "GPU temp".into(),
                    category: crate::SensorCategory::Gpu,
                    kind: crate::SensorKind::Temperature,
                    value: Some(91.0),
                },
                crate::SensorReading {
                    key: "GPU hotspot".into(),
                    name: "GPU hotspot".into(),
                    category: crate::SensorCategory::Gpu,
                    kind: crate::SensorKind::Temperature,
                    value: Some(97.5),
                },
                crate::SensorReading {
                    key: "CPU temp".into(),
                    name: "CPU temp".into(),
                    category: crate::SensorCategory::Cpu,
                    kind: crate::SensorKind::Temperature,
                    value: Some(120.0),
                },
            ],
            fans: vec![
                crate::FanReading {
                    index: 0,
                    rpm: Some(1_500),
                    min_rpm: None,
                    max_rpm: None,
                },
                crate::FanReading {
                    index: 1,
                    rpm: Some(0),
                    min_rpm: None,
                    max_rpm: None,
                },
            ],
        }),
        ..crate::MetricsSnapshot::default()
    };
    let reading = Reading::from_snapshot(&snapshot);
    // f32 快照换成 f64 有精度损失，用 1e-3 比较。
    assert!((reading.value(AlertMetric::Cpu).unwrap() - 42.0).abs() < 1e-3);
    assert!((reading.value(AlertMetric::Memory).unwrap() - 75.0).abs() < 1e-3);
    assert!((reading.value(AlertMetric::DiskFree).unwrap() - 5.0).abs() < 1e-3);
    assert_eq!(
        reading.value(AlertMetric::Thermal),
        None,
        "拿不到温度给 None"
    );
    assert!((reading.value(AlertMetric::Swap).unwrap() - 75.0).abs() < 1e-6);
    assert_eq!(reading.value(AlertMetric::Battery), Some(17.0));
    assert_eq!(
        reading.value(AlertMetric::GpuTemp),
        Some(97.5),
        "取 GPU 温度最大值"
    );
    assert_eq!(
        reading.value(AlertMetric::FanRpm),
        Some(0.0),
        "取最小风扇转速"
    );
    assert!((reading.value(AlertMetric::GpuUsage).unwrap() - 50.0).abs() < 1e-3);
    assert_eq!(reading.value(AlertMetric::MemoryPressure), Some(38.0));
    assert_eq!(
        reading.value(AlertMetric::NetworkDown),
        None,
        "快照不带网络探测"
    );
    assert_eq!(
        reading.value(AlertMetric::SmartStatus),
        None,
        "快照不带 SMART"
    );

    let empty = crate::MetricsSnapshot::default();
    let empty_reading = Reading::from_snapshot(&empty);
    assert_eq!(empty_reading.value(AlertMetric::Memory), None);
    assert_eq!(empty_reading.value(AlertMetric::DiskFree), None);
    for metric in [
        AlertMetric::Swap,
        AlertMetric::Battery,
        AlertMetric::GpuTemp,
        AlertMetric::FanRpm,
        AlertMetric::GpuUsage,
        AlertMetric::MemoryPressure,
        AlertMetric::NetworkDown,
        AlertMetric::SmartStatus,
    ] {
        assert_eq!(empty_reading.value(metric), None, "缺数据为 None 不塞 0");
    }
}

#[test]
fn hit_text_matches_frozen_wording() {
    let hit = AlertHit {
        metric: AlertMetric::Cpu,
        value: 95.0,
        threshold: 90.0,
        sustain_ms: 10_000,
        kind: AlertKind::Triggered,
    };
    assert_eq!(hit.title(), "CPU 持续偏高");
    assert_eq!(hit.body(), "CPU 占用 95%，已持续 10 秒（阈值 90%）");

    let temperature = AlertHit {
        metric: AlertMetric::Thermal,
        value: 96.45,
        threshold: 95.0,
        sustain_ms: 1_500,
        kind: AlertKind::Triggered,
    };
    assert_eq!(
        temperature.body(),
        "SoC 温度 96.5℃，已持续 1.5 秒（阈值 95℃）"
    );

    let disk = AlertHit {
        metric: AlertMetric::DiskFree,
        value: 3.0,
        threshold: 10.0,
        sustain_ms: 10_000,
        kind: AlertKind::Triggered,
    };
    assert_eq!(disk.body(), "根卷剩余 3%，已持续 10 秒（阈值 10%）");

    let fan = AlertHit {
        metric: AlertMetric::FanRpm,
        value: 0.0,
        threshold: 100.0,
        sustain_ms: 0,
        kind: AlertKind::Triggered,
    };
    assert_eq!(fan.title(), "风扇转速偏低");
    assert_eq!(fan.body(), "风扇转速 0 RPM，已持续 0 毫秒（阈值 100 RPM）");

    let recovered = AlertHit {
        metric: AlertMetric::Cpu,
        value: 40.0,
        threshold: 90.0,
        sustain_ms: 10_000,
        kind: AlertKind::Recovered,
    };
    assert_eq!(recovered.title(), "CPU 占用已恢复");
    assert_eq!(
        recovered.body(),
        "CPU 占用 40%，已回落至阈值 90% 以下，告警解除"
    );

    let restored = AlertHit {
        metric: AlertMetric::Battery,
        value: 30.0,
        threshold: 20.0,
        sustain_ms: 10_000,
        kind: AlertKind::Recovered,
    };
    assert_eq!(restored.title(), "电池电量已恢复");
    assert_eq!(
        restored.body(),
        "电池电量 30%，已回升至阈值 20% 以上，告警解除"
    );

    let offline = AlertHit {
        metric: AlertMetric::NetworkDown,
        value: 1.0,
        threshold: 1.0,
        sustain_ms: 10_000,
        kind: AlertKind::Triggered,
    };
    assert_eq!(offline.title(), "网络已断开");
    assert_eq!(offline.body(), "网络已断开，已持续 10 秒（判定阈值：断开）");
    let online = AlertHit {
        metric: AlertMetric::NetworkDown,
        value: 0.0,
        threshold: 1.0,
        sustain_ms: 10_000,
        kind: AlertKind::Recovered,
    };
    assert_eq!(online.title(), "网络已恢复");
    assert_eq!(online.body(), "网络已恢复，告警解除");

    let smart_bad = AlertHit {
        metric: AlertMetric::SmartStatus,
        value: 1.0,
        threshold: 1.0,
        sustain_ms: 10_000,
        kind: AlertKind::Triggered,
    };
    assert_eq!(smart_bad.title(), "SMART 磁盘健康异常");
    assert_eq!(
        smart_bad.body(),
        "SMART 磁盘健康异常，已持续 10 秒（判定阈值：异常）"
    );
    let smart_ok = AlertHit {
        metric: AlertMetric::SmartStatus,
        value: 0.0,
        threshold: 1.0,
        sustain_ms: 10_000,
        kind: AlertKind::Recovered,
    };
    assert_eq!(smart_ok.title(), "SMART 磁盘健康已恢复");
    assert_eq!(smart_ok.body(), "SMART 磁盘健康已恢复，告警解除");
}

#[test]
fn duration_text_covers_ms_seconds_and_fraction() {
    assert_eq!(duration_text(0), "0 毫秒");
    assert_eq!(duration_text(500), "500 毫秒");
    assert_eq!(duration_text(10_000), "10 秒");
    assert_eq!(duration_text(1_500), "1.5 秒");
}

#[test]
fn metric_ids_and_directions_are_stable() {
    assert_eq!(
        AlertMetric::ALL.map(AlertMetric::as_str),
        [
            "cpu",
            "memory",
            "diskFree",
            "thermal",
            "swap",
            "battery",
            "gpuTemp",
            "fanRpm",
            "gpuUsage",
            "memoryPressure",
            "networkDown",
            "smartStatus"
        ]
    );
    assert_eq!(AlertMetric::Battery.direction(), Direction::Below);
    assert_eq!(AlertMetric::FanRpm.direction(), Direction::Below);
    assert_eq!(AlertMetric::Swap.direction(), Direction::Above);
    assert_eq!(AlertMetric::GpuTemp.direction(), Direction::Above);
    assert_eq!(AlertMetric::GpuTemp.format_value(90.0), "90℃");
    assert_eq!(AlertMetric::FanRpm.format_value(1500.0), "1500 RPM");
    assert_eq!(AlertMetric::GpuUsage.direction(), Direction::Above);
    assert_eq!(AlertMetric::MemoryPressure.direction(), Direction::Above);
    assert_eq!(AlertMetric::NetworkDown.direction(), Direction::Above);
    assert_eq!(AlertMetric::SmartStatus.direction(), Direction::Above);
    assert_eq!(AlertMetric::GpuUsage.format_value(92.0), "92%");
    assert_eq!(AlertMetric::MemoryPressure.format_value(85.5), "85.5%");
    assert_eq!(AlertMetric::NetworkDown.format_value(1.0), "断开");
    assert_eq!(AlertMetric::NetworkDown.format_value(0.0), "正常");
    assert_eq!(AlertMetric::SmartStatus.format_value(1.0), "异常");
    assert_eq!(AlertMetric::SmartStatus.format_value(0.0), "正常");
}
