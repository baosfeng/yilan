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
    assert!(engine.update(&cpu(10.0), 2_000).is_empty());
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
}

#[test]
fn recovery_allows_retrigger_after_cooldown() {
    let mut engine = engine(AlertMetric::Cpu, 90.0, 0, 5_000);
    assert_eq!(engine.update(&cpu(95.0), 0).len(), 1);
    assert!(engine.update(&cpu(20.0), 1_000).is_empty(), "恢复不投递");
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
    let mut engine = AlertEngine::new(vec![
        AlertRule::new(AlertMetric::Cpu, 90.0, 0, 0),
        AlertRule::new(AlertMetric::Memory, 90.0, 0, 0),
        AlertRule::new(AlertMetric::DiskFree, 10.0, 0, 0),
        AlertRule::new(AlertMetric::Thermal, 95.0, 0, 0),
    ]);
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
    // 真正回到阈值内才解锁
    let cool = Reading {
        thermal_celsius: Some(60.0),
        ..Reading::default()
    };
    assert!(engine.update(&cool, 10_000).is_empty());
    assert_eq!(engine.update(&hot, 11_000).len(), 1);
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

    let empty = crate::MetricsSnapshot::default();
    assert_eq!(
        Reading::from_snapshot(&empty).value(AlertMetric::Memory),
        None
    );
    assert_eq!(
        Reading::from_snapshot(&empty).value(AlertMetric::DiskFree),
        None
    );
}

#[test]
fn hit_text_matches_frozen_wording() {
    let hit = AlertHit {
        metric: AlertMetric::Cpu,
        value: 95.0,
        threshold: 90.0,
        sustain_ms: 10_000,
    };
    assert_eq!(hit.title(), "CPU 持续偏高");
    assert_eq!(hit.body(), "CPU 占用 95%，已持续 10 秒（阈值 90%）");

    let temperature = AlertHit {
        metric: AlertMetric::Thermal,
        value: 96.45,
        threshold: 95.0,
        sustain_ms: 1_500,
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
    };
    assert_eq!(disk.body(), "根卷剩余 3%，已持续 10 秒（阈值 10%）");
}

#[test]
fn duration_text_covers_ms_seconds_and_fraction() {
    assert_eq!(duration_text(0), "0 毫秒");
    assert_eq!(duration_text(500), "500 毫秒");
    assert_eq!(duration_text(10_000), "10 秒");
    assert_eq!(duration_text(1_500), "1.5 秒");
}
