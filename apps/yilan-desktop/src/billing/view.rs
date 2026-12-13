//! 握手视图：契约冻结的六个结构 + `Balance` → 视图的转换（纯函数，可单测）。
//!
//! 字段名逐字照 `docs/12-M5契约.md`「Tauri 命令」节；前端只认这一份（`ui/src/lib/billing/types.ts`）。
//! 这里不放业务口径：level / cycle_id / 标题全部来自 `yilan-core`。

use serde::{Deserialize, Serialize};
use yilan_core::billing::{level_of, Balance, IncludedBalance, PercentLimit};

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct BillingSnapshot {
    pub generated_ms: i64,
    pub paused: bool,
    pub retry_after_ms: Option<i64>,
    pub instances: Vec<InstanceView>,
    pub aggregate: Aggregate,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct InstanceView {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub symbol: String,
    pub enabled: bool,
    pub configured: bool,
    pub visible: bool,
    pub state: String,
    pub error_kind: Option<String>,
    pub error_text: Option<String>,
    pub last_success_ms: Option<i64>,
    pub supports_usage: bool,
    pub supports_series: bool,
    pub range: String,
    pub supported_ranges: Vec<String>,
    pub balance: Option<BalanceView>,
    pub usage: Option<UsageView>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct BalanceView {
    pub currency: String,
    pub included: Option<IncludedView>,
    pub purchased: Option<f64>,
    pub windows: Vec<WindowView>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct IncludedView {
    pub remaining: f64,
    pub allowance: f64,
    pub period: Option<PeriodView>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct PeriodView {
    pub start_ms: i64,
    pub end_ms: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct WindowView {
    pub id: String,
    pub title: String,
    pub remaining: Option<f64>,
    pub used: Option<f64>,
    pub limit: Option<f64>,
    pub unit: Option<String>,
    pub resets_at_ms: Option<i64>,
    pub window_kind: Option<String>,
    pub duration_secs: Option<i64>,
    pub cycle_id: Option<String>,
    pub badge: Option<String>,
    pub level: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Aggregate {
    pub instance_count: u32,
    pub visible_count: u32,
    pub window_count: u32,
    pub unavailable_count: u32,
    pub low_count: u32,
    pub danger_count: u32,
    pub exhausted_count: u32,
    pub min_remaining: Option<f64>,
    pub min_instance_id: Option<String>,
    pub next_reset_ms: Option<i64>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct AlertPrefs {
    pub exhausted: bool,
    pub low: bool,
    pub recovered: bool,
    pub recovery: bool,
    pub recovery_min_percent: f64,
}

impl Default for AlertPrefs {
    /// 三把开关默认开，回升阈值默认 10 个百分点（契约「开关只有三把」）。
    fn default() -> Self {
        Self {
            exhausted: true,
            low: true,
            recovered: true,
            recovery: true,
            recovery_min_percent: 10.0,
        }
    }
}

/// 用量明细（仅 Ollama）：契约未冻结字段表，UI 侧同名同义。
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct UsageView {
    pub range: String,
    pub granularity: String,
    pub from_ms: i64,
    pub until_ms: i64,
    pub totals: UsageTotals,
    pub buckets: Vec<UsageBucket>,
    pub groups: Vec<UsageGroup>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct UsageTotals {
    pub request_count: u64,
    pub usage_usd: Option<f64>,
    pub input_tokens: u64,
    pub cached_input_tokens: u64,
    pub output_tokens: u64,
    /// 未识别指标合计（DeepSeek 平台 usage 是开放 map）。
    pub other: f64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct UsageGroup {
    pub id: String,
    pub label: String,
    pub request_count: u64,
    pub usage_usd: Option<f64>,
    pub input_tokens: u64,
    pub cached_input_tokens: u64,
    pub output_tokens: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct UsageBucket {
    pub from_ms: i64,
    pub until_ms: i64,
    pub partial: bool,
    pub metrics: Option<UsageTotals>,
    pub groups: Vec<UsageGroup>,
}

/// 实例状态取值（契约 `state`）：ok | unconfigured | loading | error | stale。
pub const STATE_OK: &str = "ok";
pub const STATE_UNCONFIGURED: &str = "unconfigured";
pub const STATE_LOADING: &str = "loading";
pub const STATE_ERROR: &str = "error";
pub const STATE_STALE: &str = "stale";

/// 把解码层的用量明细摊成视图层结构（仅 Ollama 有）。
/// 解码层用 `Option<u64>` 表达「该字段缺失」，视图层统一归零——用量字段缺失即 0 条，不影响图表。
impl From<&yilan_billing::Usage> for UsageView {
    fn from(usage: &yilan_billing::Usage) -> Self {
        Self {
            range: usage.range.clone(),
            granularity: usage.granularity.clone(),
            from_ms: usage.from_ms,
            until_ms: usage.until_ms,
            totals: usage_totals(&usage.totals),
            buckets: usage
                .buckets
                .iter()
                .map(|bucket| UsageBucket {
                    from_ms: bucket.from_ms,
                    until_ms: bucket.until_ms,
                    partial: bucket.partial,
                    metrics: Some(usage_totals(&bucket.metrics)),
                    groups: bucket.groups.iter().map(usage_group).collect(),
                })
                .collect(),
            groups: usage.groups.iter().map(usage_group).collect(),
        }
    }
}

fn usage_totals(metrics: &yilan_billing::UsageMetrics) -> UsageTotals {
    UsageTotals {
        request_count: metrics.request_count,
        usage_usd: metrics.usage_usd,
        input_tokens: metrics.input_tokens.unwrap_or(0),
        cached_input_tokens: metrics.cached_input_tokens.unwrap_or(0),
        output_tokens: metrics.output_tokens.unwrap_or(0),
        other: metrics.other,
    }
}

fn usage_group(group: &yilan_billing::UsageGroup) -> UsageGroup {
    let totals = UsageTotals {
        request_count: group.request_count,
        usage_usd: group.usage_usd,
        input_tokens: group.input_tokens.unwrap_or(0),
        cached_input_tokens: group.cached_input_tokens.unwrap_or(0),
        output_tokens: group.output_tokens.unwrap_or(0),
        other: 0.0,
    };
    UsageGroup {
        id: group.model.clone(),
        label: group.model.clone(),
        request_count: totals.request_count,
        usage_usd: totals.usage_usd,
        input_tokens: totals.input_tokens,
        cached_input_tokens: totals.cached_input_tokens,
        output_tokens: totals.output_tokens,
    }
}

impl From<&Balance> for BalanceView {
    fn from(balance: &Balance) -> Self {
        Self {
            currency: balance.currency.clone(),
            included: balance.included.as_ref().map(included_view),
            purchased: balance.purchased,
            windows: balance.limits.iter().map(window_view).collect(),
        }
    }
}

fn included_view(included: &IncludedBalance) -> IncludedView {
    IncludedView {
        remaining: included.remaining,
        allowance: included.allowance,
        period: included.period.map(|period| PeriodView {
            start_ms: period.start_ms,
            end_ms: period.end_ms,
        }),
    }
}

pub fn window_view(limit: &PercentLimit) -> WindowView {
    WindowView {
        id: limit.id.clone(),
        title: limit.title.clone(),
        remaining: limit.remaining,
        used: limit.used,
        limit: limit.limit,
        unit: limit.unit.clone(),
        resets_at_ms: limit.resets_at_ms,
        window_kind: limit
            .window
            .as_ref()
            .map(|window| window.kind.as_str().to_string()),
        duration_secs: limit.window.as_ref().map(|window| window.duration_secs),
        cycle_id: limit.window.as_ref().map(|window| window.cycle_id()),
        badge: limit.badge.clone(),
        // 不可得 → "unavailable"，绝不补 0（契约「告警分档」）。
        level: level_of(limit.remaining).as_str().to_string(),
    }
}

/// 顶部聚合带：只做计数与极值，跨实例不相加、不加权、不求均值（契约「口径」第 4 条）。
pub fn aggregate(instances: &[InstanceView], now_ms: i64) -> Aggregate {
    let mut out = Aggregate {
        instance_count: instances.len() as u32,
        ..Aggregate::default()
    };
    for instance in instances {
        if !instance.visible {
            continue;
        }
        out.visible_count += 1;
        let Some(balance) = instance.balance.as_ref() else {
            continue;
        };
        for window in &balance.windows {
            out.window_count += 1;
            let Some(remaining) = window.remaining else {
                out.unavailable_count += 1;
                continue;
            };
            if !remaining.is_finite() {
                out.unavailable_count += 1;
                continue;
            }
            let rate_limited = window
                .badge
                .as_deref()
                .is_some_and(|badge| badge.contains("已限流") || badge.contains("rate-limited"));
            if remaining <= 0.0 || rate_limited {
                out.exhausted_count += 1;
            } else if remaining < 0.2 {
                out.danger_count += 1;
            } else if remaining < 0.5 {
                out.low_count += 1;
            }
            if out.min_remaining.is_none_or(|current| remaining < current) {
                out.min_remaining = Some(remaining);
                out.min_instance_id = Some(instance.id.clone());
            }
            if let Some(resets_at) = window.resets_at_ms.filter(|at| *at > now_ms) {
                if out.next_reset_ms.is_none_or(|current| resets_at < current) {
                    out.next_reset_ms = Some(resets_at);
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use yilan_core::billing::{PercentLimit, QuotaWindow, WindowKind};

    const NOW: i64 = 1_763_200_000_000;

    fn window(id: &str, remaining: Option<f64>, resets_at: Option<i64>) -> WindowView {
        let limit = PercentLimit::new(id, id, remaining)
            .with_resets(resets_at)
            .with_window(Some(QuotaWindow::new(
                WindowKind::Session,
                18_000,
                NOW + 1_000,
            )));
        window_view(&limit)
    }

    fn instance(
        id: &str,
        configured: bool,
        enabled: bool,
        windows: Vec<WindowView>,
    ) -> InstanceView {
        InstanceView {
            id: id.to_string(),
            kind: id.to_string(),
            title: id.to_string(),
            symbol: "sparkles".to_string(),
            enabled,
            configured,
            visible: configured && enabled,
            state: STATE_OK.to_string(),
            error_kind: None,
            error_text: None,
            last_success_ms: Some(NOW),
            supports_usage: false,
            supports_series: false,
            range: "24h".to_string(),
            supported_ranges: Vec::new(),
            balance: Some(BalanceView {
                currency: "USD".to_string(),
                included: None,
                purchased: None,
                windows,
            }),
            usage: None,
        }
    }

    #[test]
    fn window_view_keeps_unavailable_separate_from_zero() {
        let missing = window("five_hour", None, None);
        assert_eq!(missing.remaining, None);
        assert_eq!(missing.level, "unavailable");
        let zero = window("five_hour", Some(0.0), None);
        assert_eq!(zero.remaining, Some(0.0));
        assert_eq!(zero.level, "danger");
        assert_eq!(
            zero.window_kind.as_deref(),
            Some("session"),
            "窗口种类来自 core"
        );
        assert!(zero
            .cycle_id
            .as_deref()
            .is_some_and(|id| id.starts_with("session@")));
    }

    #[test]
    fn levels_follow_contract_thresholds() {
        assert_eq!(window("w", Some(0.8), None).level, "normal");
        assert_eq!(window("w", Some(0.5), None).level, "normal");
        assert_eq!(window("w", Some(0.49), None).level, "warn");
        assert_eq!(window("w", Some(0.2), None).level, "warn");
        assert_eq!(window("w", Some(0.19), None).level, "danger");
        assert_eq!(window("w", Some(0.0), None).level, "danger");
    }

    #[test]
    fn aggregate_counts_only_visible_instances() {
        let views = vec![
            instance(
                "claude",
                true,
                true,
                vec![
                    window("five_hour", Some(0.8), Some(NOW + 3_600_000)),
                    window("seven_day", Some(0.3), Some(NOW + 2_000_000)),
                ],
            ),
            instance(
                "codex",
                true,
                true,
                vec![
                    window("primary", Some(0.0), None),
                    window("secondary", None, None),
                ],
            ),
            // 未启用 → 不参与聚合
            instance(
                "cursor",
                true,
                false,
                vec![window("month", Some(0.01), None)],
            ),
            // 未配置 → 不参与聚合
            instance(
                "deepseek",
                false,
                true,
                vec![window("balance", Some(0.01), None)],
            ),
        ];
        let agg = aggregate(&views, NOW);
        assert_eq!(agg.instance_count, 4);
        assert_eq!(agg.visible_count, 2);
        assert_eq!(agg.window_count, 4);
        assert_eq!(agg.unavailable_count, 1);
        assert_eq!(agg.exhausted_count, 1);
        assert_eq!(agg.danger_count, 0);
        assert_eq!(agg.low_count, 1);
        assert_eq!(agg.min_remaining, Some(0.0));
        assert_eq!(agg.min_instance_id.as_deref(), Some("codex"));
        // 最近的未来重置：codex 的窗口把 resets_at 对齐到窗口时刻（NOW+1s）
        assert_eq!(agg.next_reset_ms, Some(NOW + 1_000));
    }

    #[test]
    fn rate_limited_badge_counts_as_exhausted() {
        let limit = PercentLimit::new("primary", "5 小时", Some(0.6)).with_badge("已限流");
        let view = window_view(&limit);
        let instance = InstanceView {
            balance: Some(BalanceView {
                currency: "USD".to_string(),
                included: None,
                purchased: None,
                windows: vec![view],
            }),
            ..instance("codex", true, true, Vec::new())
        };
        let agg = aggregate(&[instance], NOW);
        assert_eq!(agg.exhausted_count, 1);
        assert_eq!(agg.danger_count, 0);
        assert_eq!(agg.low_count, 0);
    }

    #[test]
    fn empty_snapshot_is_all_zero_not_fake_data() {
        let agg = aggregate(&[], NOW);
        assert_eq!(agg.instance_count, 0);
        assert_eq!(agg.min_remaining, None);
        assert_eq!(agg.next_reset_ms, None);
        let snapshot = BillingSnapshot {
            generated_ms: NOW,
            paused: false,
            retry_after_ms: None,
            instances: Vec::new(),
            aggregate: agg,
        };
        let json = serde_json::to_value(&snapshot).expect("序列化");
        // 字段名与 UI 的 types.ts 逐字一致
        for key in [
            "generated_ms",
            "paused",
            "retry_after_ms",
            "instances",
            "aggregate",
        ] {
            assert!(json.get(key).is_some(), "缺字段 {key}");
        }
        assert_eq!(json["aggregate"]["unavailable_count"], 0);
        assert!(json["aggregate"]["min_remaining"].is_null());
    }
}
