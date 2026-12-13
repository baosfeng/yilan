//! 额度提醒状态机（纯函数：输入额度 + 旧状态 + 选项，输出本次提醒与**新状态**）。
//!
//! 四类通知（`docs/12-M5契约.md`「通知与刷新」）：
//! - **用尽** `exhausted`：剩余 ≤ 1%，同一周期只发一次；
//! - **偏低** `threshold(n)`：阈值表 `[5,4,3,2]`，取「不小于当前剩余的最小阈值」，
//!   只允许向更低档再触一次（断崖跳变只报一条）；
//! - **恢复** `recovered`：本周期曾用尽，且已回到用尽线以上或切到新周期；同周期只一次；
//! - **回升** `balanceRecovered`：相邻两次观测上升 ≥ 阈值（默认 10 个百分点），1 小时冷却；
//!   周期重置不算回升，恢复当轮不叠加。
//!
//! `remaining == None`（不可得）的额度**不参与评估**：拿 0 顶替会直接误报「已用尽」。

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::model::{Balance, PercentLimit, QuotaWindow, WindowKind};
use super::notice;

/// 偏低预告阈值（百分比，降序）。
pub const THRESHOLDS: [i32; 4] = [5, 4, 3, 2];
/// 用尽线（剩余百分比）：≤ 1% 即「用尽」。
pub const EXHAUSTED_PERCENT: f64 = 1.0;
/// 回升阈值默认值（百分点）。
pub const DEFAULT_RECOVERY_MIN_PERCENT: f64 = 10.0;
/// 回升通知默认冷却（秒）。
pub const DEFAULT_RECOVERY_COOLDOWN_SECS: i64 = 3_600;

/// 单个额度资源的提醒状态（每个 `instance.resource` 一条，可落盘）。
///
/// 老状态 JSON 缺字段一律按默认值解码（`serde(default)`），升级不补发通知。
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct AlertState {
    /// 上次观测的周期标识（窗口 `cycle_id` 或重置时刻占位）。
    #[serde(default)]
    pub cycle_id: Option<String>,
    /// 已提醒过的阈值（`None` = 本周期尚未提醒）。
    #[serde(default)]
    pub notified_threshold: Option<i32>,
    /// 最近一次用尽发生在哪个周期：`None` = 从未用尽，`Some("")` = 用尽但无周期信息。
    /// 两者必须可区分，否则首次用尽会被「从未用尽」拦住。
    #[serde(default)]
    pub exhausted_cycle_id: Option<String>,
    /// 上次观测的剩余比例（回升基线）。
    #[serde(default)]
    pub last_remaining: Option<f64>,
    /// 上次观测的重置时刻（切周期判定）。
    #[serde(default)]
    pub last_resets_at_ms: Option<i64>,
    /// 已就哪个周期发过「已恢复」。
    #[serde(default)]
    pub last_reset_notified_cycle_id: Option<String>,
    /// 上次回升通知时刻（冷却判定）。
    #[serde(default)]
    pub last_recovery_notified_ms: Option<i64>,
    /// 上次观测时刻。
    #[serde(default)]
    pub last_observed_ms: Option<i64>,
}

/// 评估选项：四类开关 + 回升参数 + 恢复窗口白名单 + 文案时区。
#[derive(Clone, Debug, PartialEq)]
pub struct AlertOptions {
    pub notify_exhausted: bool,
    pub notify_thresholds: bool,
    pub notify_recovered: bool,
    pub notify_recovery: bool,
    pub recovery_min_percent: f64,
    pub recovery_cooldown_secs: i64,
    /// 恢复通知的窗口白名单：`None` = 不限（缺键 = 通知）。
    pub recovered_kinds: Option<Vec<WindowKind>>,
    /// 文案时区偏移（秒），只影响正文里的 `11/15 20:00`。
    pub utc_offset_secs: i32,
}

impl Default for AlertOptions {
    fn default() -> Self {
        Self {
            notify_exhausted: true,
            notify_thresholds: true,
            notify_recovered: true,
            notify_recovery: true,
            recovery_min_percent: DEFAULT_RECOVERY_MIN_PERCENT,
            recovery_cooldown_secs: DEFAULT_RECOVERY_COOLDOWN_SECS,
            recovered_kinds: None,
            utc_offset_secs: 0,
        }
    }
}

impl AlertOptions {
    /// 恢复通知的窗口白名单判定：无窗口信息一律放行（余额型不受影响）。
    pub fn allows_recovered_kind(&self, kind: Option<WindowKind>) -> bool {
        match &self.recovered_kinds {
            None => true,
            Some(kinds) => match kind {
                None => true,
                Some(kind) => kinds.contains(&kind),
            },
        }
    }
}

/// 提醒类别。
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlertKind {
    Exhausted,
    Threshold(i32),
    Recovered,
    BalanceRecovered,
}

impl AlertKind {
    /// 落库 / 日志用的稳定字符串。
    pub fn as_str(self) -> String {
        match self {
            AlertKind::Exhausted => "exhausted".to_string(),
            AlertKind::Threshold(n) => format!("threshold:{n}"),
            AlertKind::Recovered => "recovered".to_string(),
            AlertKind::BalanceRecovered => "balance_recovered".to_string(),
        }
    }

    /// 标题后缀（冻结文案）。
    pub fn title_suffix(self) -> &'static str {
        match self {
            AlertKind::Exhausted => notice::SUFFIX_EXHAUSTED,
            AlertKind::Threshold(_) => notice::SUFFIX_LOW,
            AlertKind::Recovered => notice::SUFFIX_RECOVERED,
            AlertKind::BalanceRecovered => notice::SUFFIX_RECOVERY,
        }
    }
}

/// 一条待投递的提醒（标题 / 正文已按冻结文案生成）。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct AlertEvent {
    /// 状态键 `instance.resource`。
    pub key: String,
    pub instance_id: String,
    pub resource_id: String,
    pub kind: AlertKind,
    pub window_title: String,
    pub title: String,
    pub body: String,
    pub remaining_percent: f64,
    pub previous_percent: Option<f64>,
    pub resets_at_ms: Option<i64>,
}

/// 单个额度的观测输入。
pub struct AlertObservation<'a> {
    pub instance_id: &'a str,
    pub provider_title: &'a str,
    pub limit: &'a PercentLimit,
    pub now_ms: i64,
}

/// 单个额度的评估结果：本次提醒 + 新状态（原状态不被修改）。
pub struct AlertDecision {
    pub events: Vec<AlertEvent>,
    pub next: AlertState,
}

/// 整份余额的观测输入（一页里一个实例的全部额度）。
pub struct BalanceObservation<'a> {
    pub instance_id: &'a str,
    pub provider_title: &'a str,
    pub balance: &'a Balance,
    pub now_ms: i64,
}

/// 整份余额的评估结果：提醒并集 + 更新后的状态表。
pub struct BatchDecision {
    pub events: Vec<AlertEvent>,
    pub states: HashMap<String, AlertState>,
}

/// 当前剩余命中的阈值：取「不小于当前剩余的最小阈值」（3.7% → 4、6% → None）。
pub fn reached_threshold(remaining: f64) -> Option<i32> {
    if !remaining.is_finite() {
        return None;
    }
    let percent = remaining * 100.0;
    if percent < 0.0 {
        return None;
    }
    THRESHOLDS
        .iter()
        .copied()
        .filter(|t| f64::from(*t) >= percent)
        .min()
}

/// 是否到用尽线（剩余百分比 ≤ 1）。
pub fn is_exhausted(remaining: f64) -> bool {
    remaining.is_finite() && remaining * 100.0 <= EXHAUSTED_PERCENT
}

/// 是否切了周期：重置时刻前进，且（有窗口时）周期标识也变了。
pub fn is_reset(
    previous: &AlertState,
    window: Option<&QuotaWindow>,
    resets_at_ms: Option<i64>,
) -> bool {
    let (Some(current), Some(previous_ms)) = (resets_at_ms, previous.last_resets_at_ms) else {
        return false;
    };
    if current <= previous_ms {
        return false;
    }
    if let Some(window) = window {
        let cycle = window.cycle_id();
        if previous.cycle_id.as_deref() == Some(cycle.as_str()) {
            return false;
        }
    }
    true
}

/// 上一周期该额度是否用尽过 —— 恢复通知的唯一门槛。
pub fn was_exhausted_in_previous_cycle(state: &AlertState) -> bool {
    match state.exhausted_cycle_id.as_deref() {
        None => false,
        Some(exhausted) => match state.cycle_id.as_deref() {
            // 无周期信息的 provider 无法比较周期，按「曾用尽」处理
            None => true,
            Some(cycle) => exhausted == cycle,
        },
    }
}

/// 回升的百分点（保留 0.1，消掉浮点噪声；没有基线或未上升 → 0）。
pub fn recovered_percent(previous: Option<f64>, current: f64) -> f64 {
    let Some(previous) = previous.filter(|v| v.is_finite()) else {
        return 0.0;
    };
    let delta = (current - previous) * 100.0;
    if !delta.is_finite() || delta <= 0.0 {
        return 0.0;
    }
    (delta * 10.0).round() / 10.0
}

/// 回升通知冷却是否已过。
pub fn cooldown_elapsed(last_notified_ms: Option<i64>, now_ms: i64, cooldown_secs: i64) -> bool {
    match last_notified_ms {
        None => true,
        Some(last) => now_ms - last >= cooldown_secs.max(0) * 1_000,
    }
}

/// 评估单个额度。
pub fn evaluate(
    obs: &AlertObservation<'_>,
    state: &AlertState,
    opts: &AlertOptions,
) -> AlertDecision {
    let Some(remaining) = obs.limit.remaining.filter(|v| v.is_finite()) else {
        // 不可得：状态原样返回，既不提醒也不刷新基线
        return AlertDecision {
            events: Vec::new(),
            next: state.clone(),
        };
    };

    let mut next = state.clone();
    let window = obs.limit.window.as_ref();
    let cycle_id = window.map(QuotaWindow::cycle_id).or_else(|| {
        obs.limit
            .resets_at_ms
            .map(|ms| format!("reset@{}", ms.div_euclid(1_000)))
    });
    let did_reset = is_reset(state, window, obs.limit.resets_at_ms);
    let exhausted_now = is_exhausted(remaining);
    let window_title = window
        .map(QuotaWindow::title)
        .unwrap_or_else(|| obs.limit.title.clone());
    let exhaustion_key = cycle_id.clone().unwrap_or_default();
    let previous_percent = state.last_remaining.map(|v| v * 100.0);
    let mut events = Vec::new();
    let mut recovered_this_round = false;

    // 1) 恢复：只对本（上）周期用尽过的额度生效；同周期只发一次
    let should_notify_reset = cycle_id
        .as_deref()
        .is_some_and(|cycle| state.last_reset_notified_cycle_id.as_deref() != Some(cycle));
    let reset_already_notified = did_reset && !should_notify_reset;
    if !exhausted_now && !reset_already_notified && was_exhausted_in_previous_cycle(state) {
        next.exhausted_cycle_id = None;
        // 恢复后剩余仍可能落在偏低区间：记下当前档次，同档不再重复预告
        next.notified_threshold = reached_threshold(remaining);
        if did_reset {
            next.last_reset_notified_cycle_id = cycle_id.clone();
        }
        recovered_this_round = true;
        if opts.notify_recovered && opts.allows_recovered_kind(window.map(|w| w.kind)) {
            events.push(build_event(
                obs,
                &window_title,
                AlertKind::Recovered,
                remaining,
                previous_percent,
                opts.utc_offset_secs,
            ));
        }
    }

    // 2) 回升：周期重置不算回升（否则每 5 小时一条），恢复当轮不叠加
    if !did_reset
        && !recovered_this_round
        && opts.notify_recovery
        && cooldown_elapsed(
            state.last_recovery_notified_ms,
            obs.now_ms,
            opts.recovery_cooldown_secs,
        )
    {
        let delta = recovered_percent(state.last_remaining, remaining);
        if opts.recovery_min_percent > 0.0 && delta >= opts.recovery_min_percent {
            events.push(build_event(
                obs,
                &window_title,
                AlertKind::BalanceRecovered,
                remaining,
                previous_percent,
                opts.utc_offset_secs,
            ));
            next.last_recovery_notified_ms = Some(obs.now_ms);
        }
    }

    // 3) 周期切过就重新计数
    if cycle_id.as_deref() != state.cycle_id.as_deref() || did_reset {
        next.notified_threshold = None;
    }
    next.cycle_id = cycle_id;

    // 3a) 用尽：同一周期只发一次（记录只在真发过时写入，避免关掉开关后收到「已恢复」）
    if exhausted_now {
        if next.exhausted_cycle_id.as_deref() != Some(exhaustion_key.as_str())
            && opts.notify_exhausted
        {
            events.push(build_event(
                obs,
                &window_title,
                AlertKind::Exhausted,
                remaining,
                previous_percent,
                opts.utc_offset_secs,
            ));
            next.exhausted_cycle_id = Some(exhaustion_key);
        }
    } else if let Some(threshold) = reached_threshold(remaining) {
        // 只允许向更低档再触一次：断崖跳变只报一条
        if next
            .notified_threshold
            .is_none_or(|notified| threshold < notified)
        {
            if opts.notify_thresholds && !recovered_this_round {
                events.push(build_event(
                    obs,
                    &window_title,
                    AlertKind::Threshold(threshold),
                    remaining,
                    previous_percent,
                    opts.utc_offset_secs,
                ));
            }
            next.notified_threshold = Some(threshold);
        }
    } else if next.notified_threshold.is_some() {
        // 回到 >5%：清空记录，下次下降可再次提醒
        next.notified_threshold = None;
    }

    // 4) 刷新观测基线
    next.last_remaining = Some(remaining);
    if obs.limit.resets_at_ms.is_some() {
        next.last_resets_at_ms = obs.limit.resets_at_ms;
    }
    next.last_observed_ms = Some(obs.now_ms);

    AlertDecision { events, next }
}

/// 评估整份余额：内含额度（键 `included`）+ 每条百分比限额（键 = `limit.id`）。
pub fn evaluate_balance(
    obs: &BalanceObservation<'_>,
    states: &HashMap<String, AlertState>,
    opts: &AlertOptions,
) -> BatchDecision {
    let mut events = Vec::new();
    let mut next = states.clone();

    if let Some(included) = obs.balance.included.as_ref() {
        if let Some(fraction) = included.remaining_fraction() {
            let period = included.period;
            let window = period
                .filter(|p| p.duration_secs() > 0)
                .map(|p| QuotaWindow::new(WindowKind::Monthly, p.duration_secs(), p.end_ms));
            let limit = PercentLimit::new("included", "内含", Some(fraction))
                .with_resets(period.map(|p| p.end_ms))
                .with_window(window);
            let key = format!("{}.included", obs.instance_id);
            let decision = evaluate(
                &AlertObservation {
                    instance_id: obs.instance_id,
                    provider_title: obs.provider_title,
                    limit: &limit,
                    now_ms: obs.now_ms,
                },
                states.get(&key).unwrap_or(&AlertState::default()),
                opts,
            );
            events.extend(decision.events);
            next.insert(key, decision.next);
        }
    }

    for limit in &obs.balance.limits {
        if limit.remaining.is_none() {
            continue;
        }
        let key = format!("{}.{}", obs.instance_id, limit.id);
        let decision = evaluate(
            &AlertObservation {
                instance_id: obs.instance_id,
                provider_title: obs.provider_title,
                limit,
                now_ms: obs.now_ms,
            },
            states.get(&key).unwrap_or(&AlertState::default()),
            opts,
        );
        events.extend(decision.events);
        next.insert(key, decision.next);
    }

    BatchDecision {
        events,
        states: next,
    }
}

fn build_event(
    obs: &AlertObservation<'_>,
    window_title: &str,
    kind: AlertKind,
    remaining: f64,
    previous_percent: Option<f64>,
    utc_offset_secs: i32,
) -> AlertEvent {
    let remaining_percent = remaining * 100.0;
    let body = match kind {
        AlertKind::Exhausted | AlertKind::Threshold(_) => {
            notice::body_remaining(remaining_percent, obs.limit.resets_at_ms, utc_offset_secs)
        }
        AlertKind::Recovered => {
            notice::body_recovered(remaining_percent, obs.limit.resets_at_ms, utc_offset_secs)
        }
        AlertKind::BalanceRecovered => {
            notice::body_recovery(previous_percent.unwrap_or(0.0), remaining_percent)
        }
    };
    AlertEvent {
        key: format!("{}.{}", obs.instance_id, obs.limit.id),
        instance_id: obs.instance_id.to_string(),
        resource_id: obs.limit.id.clone(),
        kind,
        window_title: window_title.to_string(),
        title: notice::event_title(obs.provider_title, window_title, kind.title_suffix()),
        body,
        remaining_percent,
        previous_percent,
        resets_at_ms: obs.limit.resets_at_ms,
    }
}

#[cfg(test)]
mod tests;
