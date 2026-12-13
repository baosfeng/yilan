//! Cursor（`/api/usage-summary`）额度解码 —— 纯函数，离线可测。
//!
//! 主窗口优先级：`individualUsage.overall` > `individualUsage.plan` > `teamUsage.pooled`。
//! 金额字段单位是**分**，展示时换算成美元（`unit = "USD"`）。

use serde::Deserialize;
use yilan_core::billing::{
    remaining_from_amounts, remaining_from_used_percent, Balance, PercentLimit, QuotaWindow,
    WindowKind,
};

use crate::decode::{invalid_json, parse_rfc3339_ms, Decoded};
use crate::error::DecodeError;

/// 无限制角标。
pub const UNLIMITED_BADGE: &str = "无限制";
const DEFAULT_MONTH_MS: i64 = 30 * 86_400_000;

#[derive(Debug, Default, Deserialize)]
struct AmountDto {
    #[serde(default)]
    used: Option<f64>,
    #[serde(default)]
    limit: Option<f64>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PlanDto {
    #[serde(default)]
    used: Option<f64>,
    #[serde(default)]
    limit: Option<f64>,
    #[serde(default)]
    total_percent_used: Option<f64>,
    #[serde(default)]
    auto_percent_used: Option<f64>,
    #[serde(default)]
    api_percent_used: Option<f64>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct IndividualDto {
    #[serde(default)]
    plan: Option<PlanDto>,
    #[serde(default)]
    overall: Option<AmountDto>,
    #[serde(default)]
    on_demand: Option<AmountDto>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TeamDto {
    #[serde(default)]
    pooled: Option<AmountDto>,
    #[serde(default)]
    on_demand: Option<AmountDto>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ResponseDto {
    #[serde(default)]
    billing_cycle_start: Option<String>,
    #[serde(default)]
    billing_cycle_end: Option<String>,
    #[serde(default)]
    is_unlimited: Option<bool>,
    #[serde(default)]
    individual_usage: Option<IndividualDto>,
    #[serde(default)]
    team_usage: Option<TeamDto>,
}

/// 解析 `GET /api/usage-summary` 响应。
pub fn decode(body: &str) -> Result<Decoded, DecodeError> {
    let dto: ResponseDto = serde_json::from_str(body).map_err(|_| invalid_json("Cursor"))?;
    let window = cycle_window(&dto);
    let mut limits = Vec::new();
    if let Some(limit) = main_limit(&dto, window.clone()) {
        limits.push(limit);
    }
    if let Some(limit) = on_demand_limit(&dto) {
        limits.push(limit);
    }
    if limits.is_empty() {
        return Err(DecodeError::invalid("响应里没有额度数据（接口可能已变更）"));
    }
    Ok(Decoded::new(Balance::usd().with_limits(limits)))
}

/// 计费周期 → 月窗口（起始缺失按 30 天算时长）。
fn cycle_window(dto: &ResponseDto) -> Option<QuotaWindow> {
    let end_ms = dto
        .billing_cycle_end
        .as_deref()
        .and_then(parse_rfc3339_ms)?;
    let duration_ms = dto
        .billing_cycle_start
        .as_deref()
        .and_then(parse_rfc3339_ms)
        .map(|start_ms| (end_ms - start_ms).max(86_400_000))
        .unwrap_or(DEFAULT_MONTH_MS);
    Some(QuotaWindow::new(
        WindowKind::Monthly,
        duration_ms / 1_000,
        end_ms,
    ))
}

fn main_limit(dto: &ResponseDto, window: Option<QuotaWindow>) -> Option<PercentLimit> {
    if dto.is_unlimited == Some(true) {
        return Some(
            PercentLimit::new("cursor-plan", "本月", Some(1.0))
                .with_resets(window.as_ref().map(|window| window.resets_at_ms))
                .with_window(window)
                .with_badge(UNLIMITED_BADGE),
        );
    }
    if let Some(overall) = dto
        .individual_usage
        .as_ref()
        .and_then(|usage| usage.overall.as_ref())
    {
        if let (Some(used), Some(limit)) = (overall.used, overall.limit) {
            if limit > 0.0 {
                return Some(amount_limit("cursor-plan", "个人额度", used, limit, window));
            }
        }
    }
    if let Some(plan) = dto
        .individual_usage
        .as_ref()
        .and_then(|usage| usage.plan.as_ref())
    {
        if let Some(percent) = plan_percent(plan) {
            let resets_at_ms = window.as_ref().map(|window| window.resets_at_ms);
            return Some(
                PercentLimit::new(
                    "cursor-plan",
                    "本月",
                    remaining_from_used_percent(Some(percent)),
                )
                .with_resets(resets_at_ms)
                .with_window(window)
                .with_amounts(
                    plan.used.map(|value| value / 100.0),
                    plan.limit.map(|value| value / 100.0),
                    Some("currency"),
                ),
            );
        }
    }
    if let Some(pooled) = dto
        .team_usage
        .as_ref()
        .and_then(|usage| usage.pooled.as_ref())
    {
        if let (Some(used), Some(limit)) = (pooled.used, pooled.limit) {
            if limit > 0.0 {
                return Some(amount_limit("cursor-plan", "团队池", used, limit, window));
            }
        }
    }
    None
}

/// 计划已用百分比：优先 `totalPercentUsed`，其次 `auto + api`。
fn plan_percent(plan: &PlanDto) -> Option<f64> {
    if let Some(total) = plan.total_percent_used {
        return Some(total);
    }
    match (plan.auto_percent_used, plan.api_percent_used) {
        (Some(auto), Some(api)) => Some(auto + api),
        (Some(auto), None) => Some(auto),
        (None, Some(api)) => Some(api),
        (None, None) => None,
    }
}

fn on_demand_limit(dto: &ResponseDto) -> Option<PercentLimit> {
    let candidates = [
        dto.individual_usage
            .as_ref()
            .and_then(|usage| usage.on_demand.as_ref()),
        dto.team_usage
            .as_ref()
            .and_then(|usage| usage.on_demand.as_ref()),
    ];
    for amount in candidates.into_iter().flatten() {
        if let (Some(used), Some(limit)) = (amount.used, amount.limit) {
            if limit > 0.0 {
                return Some(amount_limit(
                    "cursor-on-demand",
                    "按量付费",
                    used,
                    limit,
                    None,
                ));
            }
        }
    }
    None
}

/// 分值金额 → 百分比限额（分 → 美元）。
fn amount_limit(
    id: &str,
    title: &str,
    used: f64,
    limit: f64,
    window: Option<QuotaWindow>,
) -> PercentLimit {
    let resets_at_ms = window.as_ref().map(|window| window.resets_at_ms);
    PercentLimit::new(id, title, remaining_from_amounts(Some(used), Some(limit)))
        .with_resets(resets_at_ms)
        .with_window(window)
        .with_amounts(Some(used / 100.0), Some(limit / 100.0), Some("USD"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = r#"
    {
      "billingCycleStart": "2025-11-01T00:00:00Z",
      "billingCycleEnd": "2025-12-01T00:00:00Z",
      "isUnlimited": false,
      "individualUsage": {
        "overall": { "used": 500, "limit": 2000 },
        "plan": { "totalPercentUsed": 90.0 },
        "onDemand": { "used": 100, "limit": 500 }
      },
      "teamUsage": { "pooled": { "used": 1, "limit": 2 } }
    }"#;

    #[test]
    fn overall_has_priority_and_window_is_monthly() {
        let decoded = decode(FIXTURE).unwrap();
        let plan = decoded.balance.limit("cursor-plan").unwrap();
        assert_eq!(plan.remaining, Some(0.75));
        assert_eq!(plan.title, "个人额度");
        assert_eq!(plan.used, Some(5.0));
        assert_eq!(plan.limit, Some(20.0));
        assert_eq!(plan.unit.as_deref(), Some("USD"));
        let window = plan.window.as_ref().unwrap();
        assert_eq!(window.kind, WindowKind::Monthly);
        assert_eq!(window.duration_secs, 30 * 86_400);
        assert_eq!(window.cycle_id(), "monthly@1764547200");

        let on_demand = decoded.balance.limit("cursor-on-demand").unwrap();
        assert_eq!(on_demand.remaining, Some(0.8));
        assert!(on_demand.window.is_none(), "按量付费无窗口");
    }

    #[test]
    fn unlimited_short_circuits() {
        let body = r#"{"isUnlimited": true, "billingCycleEnd": "2025-12-01T00:00:00Z"}"#;
        let decoded = decode(body).unwrap();
        let plan = &decoded.balance.limits[0];
        assert_eq!(plan.remaining, Some(1.0));
        assert_eq!(plan.badge.as_deref(), Some(UNLIMITED_BADGE));
    }

    #[test]
    fn plan_percent_falls_back_to_auto_plus_api() {
        let body = r#"{"individualUsage":{"plan":{"autoPercentUsed":10,"apiPercentUsed":15,"used":100,"limit":1000}}}"#;
        let decoded = decode(body).unwrap();
        let plan = &decoded.balance.limits[0];
        assert_eq!(plan.remaining, Some(0.75));
        assert_eq!(plan.title, "本月");
    }

    #[test]
    fn team_pool_and_bad_payload() {
        let body = r#"{"teamUsage":{"pooled":{"used":100,"limit":400}}}"#;
        let decoded = decode(body).unwrap();
        assert_eq!(decoded.balance.limits[0].title, "团队池");
        assert_eq!(decoded.balance.limits[0].remaining, Some(0.75));

        assert_eq!(decode("{").unwrap_err().kind_str(), "invalid");
        assert_eq!(decode("{}").unwrap_err().kind_str(), "invalid");
    }
}
