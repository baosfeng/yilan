//! 提醒状态机的单测：四类通知的触发、去重与恢复门槛。
use super::*;

const NOW: i64 = 1_763_236_800_000;

fn window(resets_at_ms: i64) -> QuotaWindow {
    QuotaWindow::new(WindowKind::Session, 18_000, resets_at_ms)
}

fn limit_with(remaining: Option<f64>, resets_at_ms: Option<i64>) -> PercentLimit {
    let window = resets_at_ms.map(window);
    PercentLimit::new("session", "5 小时", remaining)
        .with_resets(resets_at_ms)
        .with_window(window)
}

fn run(
    limit: &PercentLimit,
    state: &AlertState,
    opts: &AlertOptions,
    now_ms: i64,
) -> AlertDecision {
    evaluate(
        &AlertObservation {
            instance_id: "claude",
            provider_title: "Claude",
            limit,
            now_ms,
        },
        state,
        opts,
    )
}

#[test]
fn exhausted_fires_once_per_cycle() {
    let opts = AlertOptions {
        utc_offset_secs: 8 * 3_600,
        ..AlertOptions::default()
    };
    let limit = limit_with(Some(0.004), Some(NOW));
    let first = run(&limit, &AlertState::default(), &opts, NOW);
    assert_eq!(first.events.len(), 1);
    assert_eq!(first.events[0].kind, AlertKind::Exhausted);
    assert_eq!(first.events[0].title, "Claude · 5 小时额度已用尽");
    assert_eq!(first.events[0].body, "剩余 0.4%，11/16 04:00 重置");

    let second = run(&limit, &first.next, &opts, NOW + 60_000);
    assert!(second.events.is_empty(), "同周期不应重发用尽");
}

#[test]
fn cliff_jump_reports_single_threshold() {
    let opts = AlertOptions::default();
    let high = limit_with(Some(0.30), Some(NOW));
    let base = run(&high, &AlertState::default(), &opts, NOW);
    assert!(base.events.is_empty());

    let low = limit_with(Some(0.025), Some(NOW));
    let jump = run(&low, &base.next, &opts, NOW + 60_000);
    assert_eq!(jump.events.len(), 1, "断崖跳变只报一条");
    assert_eq!(jump.events[0].kind, AlertKind::Threshold(3));
}

#[test]
fn lower_tier_fires_again() {
    let opts = AlertOptions::default();
    let first = run(
        &limit_with(Some(0.045), Some(NOW)),
        &AlertState::default(),
        &opts,
        NOW,
    );
    assert_eq!(first.events[0].kind, AlertKind::Threshold(5));

    let second = run(
        &limit_with(Some(0.035), Some(NOW)),
        &first.next,
        &opts,
        NOW + 60_000,
    );
    assert_eq!(second.events.len(), 1);
    assert_eq!(second.events[0].kind, AlertKind::Threshold(4));
}

#[test]
fn recovering_above_five_clears_threshold() {
    let opts = AlertOptions::default();
    let low = run(
        &limit_with(Some(0.045), Some(NOW)),
        &AlertState::default(),
        &opts,
        NOW,
    );
    let back = run(
        &limit_with(Some(0.30), Some(NOW)),
        &low.next,
        &opts,
        NOW + 60_000,
    );
    // 回升（4.5% → 30%）会发一条「回升」，但不应再发阈值提醒
    assert!(back
        .events
        .iter()
        .all(|event| !matches!(event.kind, AlertKind::Threshold(_))));
    assert_eq!(back.next.notified_threshold, None);

    let again = run(
        &limit_with(Some(0.045), Some(NOW)),
        &back.next,
        &opts,
        NOW + 120_000,
    );
    assert_eq!(again.events.len(), 1);
    assert_eq!(again.events[0].kind, AlertKind::Threshold(5));
}

#[test]
fn recovery_requires_previous_exhaustion_and_new_cycle() {
    let opts = AlertOptions::default();
    let exhausted = run(
        &limit_with(Some(0.004), Some(NOW)),
        &AlertState::default(),
        &opts,
        NOW,
    );
    assert_eq!(exhausted.events[0].kind, AlertKind::Exhausted);

    // 新周期（重置时刻前进），剩余回满
    let next_cycle = NOW + 18_000_000;
    let recovered = run(
        &limit_with(Some(1.0), Some(next_cycle)),
        &exhausted.next,
        &opts,
        NOW + 60_000,
    );
    assert_eq!(recovered.events.len(), 1);
    assert_eq!(recovered.events[0].kind, AlertKind::Recovered);
    assert_eq!(recovered.events[0].title, "Claude · 5 小时额度已恢复");

    // 同周期只发一次
    let repeat = run(
        &limit_with(Some(1.0), Some(next_cycle)),
        &recovered.next,
        &opts,
        NOW + 120_000,
    );
    assert!(repeat.events.is_empty());
}

#[test]
fn recovery_silent_without_prior_exhaustion() {
    let opts = AlertOptions::default();
    let high = run(
        &limit_with(Some(0.30), Some(NOW)),
        &AlertState::default(),
        &opts,
        NOW,
    );
    let next_cycle = NOW + 18_000_000;
    let later = run(
        &limit_with(Some(1.0), Some(next_cycle)),
        &high.next,
        &opts,
        NOW + 60_000,
    );
    assert!(later.events.is_empty(), "没用尽过的额度换周期也不通知");
}

#[test]
fn same_cycle_top_up_counts_as_recovery_only() {
    let opts = AlertOptions::default();
    let exhausted = run(
        &limit_with(Some(0.005), Some(NOW)),
        &AlertState::default(),
        &opts,
        NOW,
    );
    let topped_up = run(
        &limit_with(Some(0.60), Some(NOW)),
        &exhausted.next,
        &opts,
        NOW + 60_000,
    );
    assert_eq!(topped_up.events.len(), 1);
    assert_eq!(topped_up.events[0].kind, AlertKind::Recovered);
}

#[test]
fn balance_recovery_has_cooldown_and_skips_reset() {
    let opts = AlertOptions::default();
    let low = run(
        &limit_with(Some(0.30), Some(NOW)),
        &AlertState::default(),
        &opts,
        NOW,
    );
    let up = run(
        &limit_with(Some(0.45), Some(NOW)),
        &low.next,
        &opts,
        NOW + 60_000,
    );
    assert_eq!(up.events.len(), 1);
    assert_eq!(up.events[0].kind, AlertKind::BalanceRecovered);
    assert_eq!(up.events[0].body, "剩余 30% → 45%（+15 个百分点）");

    // 冷却期内再升不发
    let again = run(
        &limit_with(Some(0.60), Some(NOW)),
        &up.next,
        &opts,
        NOW + 120_000,
    );
    assert!(again.events.is_empty());

    // 周期重置不算回升
    let reset = run(
        &limit_with(Some(1.0), Some(NOW + 18_000_000)),
        &again.next,
        &opts,
        NOW + 7_200_000,
    );
    assert!(reset.events.is_empty(), "重置回满不是回升");
}

#[test]
fn unavailable_remaining_is_skipped_entirely() {
    let opts = AlertOptions::default();
    let decision = run(
        &limit_with(None, Some(NOW)),
        &AlertState::default(),
        &opts,
        NOW,
    );
    assert!(decision.events.is_empty());
    assert_eq!(decision.next, AlertState::default());
}

#[test]
fn disabled_exhausted_does_not_arm_recovery() {
    let opts = AlertOptions {
        notify_exhausted: false,
        ..AlertOptions::default()
    };
    let exhausted = run(
        &limit_with(Some(0.004), Some(NOW)),
        &AlertState::default(),
        &opts,
        NOW,
    );
    let next_cycle = NOW + 18_000_000;
    let later = run(
        &limit_with(Some(1.0), Some(next_cycle)),
        &exhausted.next,
        &opts,
        NOW + 60_000,
    );
    assert!(later.events.is_empty(), "没发过用尽就不该收到恢复");
}

#[test]
fn no_cycle_info_uses_empty_string_key() {
    let opts = AlertOptions::default();
    let bare = PercentLimit::new("balance", "余额", Some(0.005));
    let first = run(&bare, &AlertState::default(), &opts, NOW);
    assert_eq!(first.events[0].kind, AlertKind::Exhausted);
    assert_eq!(first.next.exhausted_cycle_id.as_deref(), Some(""));

    let second = run(&bare, &first.next, &opts, NOW + 60_000);
    assert!(second.events.is_empty());
}

#[test]
fn recovery_window_whitelist() {
    let opts = AlertOptions {
        recovered_kinds: Some(vec![WindowKind::Weekly]),
        ..AlertOptions::default()
    };
    let exhausted = run(
        &limit_with(Some(0.004), Some(NOW)),
        &AlertState::default(),
        &opts,
        NOW,
    );
    assert_eq!(exhausted.events[0].kind, AlertKind::Exhausted);

    let next_cycle = NOW + 18_000_000;
    let recovered = run(
        &limit_with(Some(1.0), Some(next_cycle)),
        &exhausted.next,
        &opts,
        NOW + 60_000,
    );
    assert!(recovered.events.is_empty(), "会话窗不在白名单里");
}

#[test]
fn evaluate_balance_walks_included_and_limits() {
    let opts = AlertOptions::default();
    let balance = Balance::usd()
        .with_included(Some(super::super::model::IncludedBalance::new(
            0.4, 10.0, None,
        )))
        .with_limits(vec![
            PercentLimit::new("session", "5 小时", Some(0.004)),
            PercentLimit::new("weekly", "每周", None),
        ]);
    let decision = evaluate_balance(
        &BalanceObservation {
            instance_id: "ollama",
            provider_title: "Ollama",
            balance: &balance,
            now_ms: NOW,
        },
        &HashMap::new(),
        &opts,
    );
    assert_eq!(decision.events.len(), 2, "内含 4%（偏低）+ 会话用尽各一条");
    assert!(decision.states.contains_key("ollama.included"));
    assert!(decision.states.contains_key("ollama.session"));
    assert!(
        !decision.states.contains_key("ollama.weekly"),
        "不可得的额度不落状态"
    );
}
