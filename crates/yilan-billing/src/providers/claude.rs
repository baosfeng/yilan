//! Claude（Anthropic OAuth usage）额度解码 —— 纯函数，离线可测。
//!
//! `utilization` 是**已用**百分比（0–100）；换算成剩余在 provider 内完成。
//! 字段缺失 / `null`（Free 计划）视为该窗口不存在；一条窗口都没有 → `invalid`。

use serde::Deserialize;
use yilan_core::billing::{
    remaining_from_amounts, remaining_from_used_percent, Balance, PercentLimit, QuotaWindow,
    WindowKind,
};

use crate::decode::{invalid_json, parse_rfc3339_ms, Decoded};
use crate::error::DecodeError;

#[derive(Debug, Default, Deserialize)]
struct WindowDto {
    #[serde(default)]
    utilization: Option<f64>,
    #[serde(default)]
    resets_at: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct ExtraUsageDto {
    #[serde(default)]
    is_enabled: Option<bool>,
    #[serde(default)]
    monthly_limit: Option<f64>,
    #[serde(default)]
    used_credits: Option<f64>,
}

#[derive(Debug, Default, Deserialize)]
struct ResponseDto {
    #[serde(default)]
    five_hour: Option<WindowDto>,
    #[serde(default)]
    seven_day: Option<WindowDto>,
    #[serde(default)]
    seven_day_sonnet: Option<WindowDto>,
    #[serde(default)]
    seven_day_opus: Option<WindowDto>,
    #[serde(default)]
    extra_usage: Option<ExtraUsageDto>,
}

/// 窗口白名单：(响应键, 限额 id, 展示名, 窗口时长)。
pub const WINDOWS: [(&str, &str, &str, i64); 4] = [
    ("five_hour", "claude-session", "5 小时", 18_000),
    ("seven_day", "claude-weekly", "每周", 604_800),
    (
        "seven_day_sonnet",
        "claude-weekly-sonnet",
        "每周 · Sonnet",
        604_800,
    ),
    (
        "seven_day_opus",
        "claude-weekly-opus",
        "每周 · Opus",
        604_800,
    ),
];

/// 解析 `GET /api/oauth/usage` 响应。
pub fn decode(body: &str) -> Result<Decoded, DecodeError> {
    let dto: ResponseDto = serde_json::from_str(body).map_err(|_| invalid_json("Claude"))?;
    let windows: [(&str, Option<&WindowDto>); 4] = [
        ("five_hour", dto.five_hour.as_ref()),
        ("seven_day", dto.seven_day.as_ref()),
        ("seven_day_sonnet", dto.seven_day_sonnet.as_ref()),
        ("seven_day_opus", dto.seven_day_opus.as_ref()),
    ];
    let mut limits = Vec::new();
    for (key, window) in windows {
        let Some(window) = window else { continue };
        let Some(utilization) = window.utilization else {
            continue;
        };
        let meta = WINDOWS.iter().find(|(candidate, ..)| *candidate == key);
        let Some((_, id, title, duration)) = meta else {
            continue;
        };
        let resets_at_ms = window.resets_at.as_deref().and_then(parse_rfc3339_ms);
        let quota_window = resets_at_ms
            .map(|ms| QuotaWindow::new(WindowKind::from_secs(*duration), *duration, ms));
        limits.push(
            PercentLimit::new(*id, *title, remaining_from_used_percent(Some(utilization)))
                .with_resets(resets_at_ms)
                .with_window(quota_window),
        );
    }

    if let Some(extra) = dto.extra_usage.as_ref() {
        // 契约：仅 is_enabled == true 且 monthly_limit > 0 时产出「额外用量」行
        let limit_amount = extra.monthly_limit.filter(|value| *value > 0.0);
        if extra.is_enabled == Some(true) {
            if let (Some(limit_amount), Some(used)) = (limit_amount, extra.used_credits) {
                // 契约：`unit` 是**单位类别**字面量（`currency` / `credits`），不是币种代码。
                // UI 的 `windowUsageText` 按 `unit === "currency"` 走金额格式化；
                // 币种由实例级 `balance.currency` 决定，窗口级不再重复携带。
                let unit = "currency";
                limits.push(
                    PercentLimit::new(
                        "claude-extra",
                        "额外用量",
                        remaining_from_amounts(Some(used), Some(limit_amount)),
                    )
                    .with_amounts(Some(used), Some(limit_amount), Some(unit)),
                );
            }
        }
    }

    if limits.is_empty() {
        return Err(DecodeError::invalid(
            "响应里没有额度窗口（可能是非订阅账号，或接口已变更）",
        ));
    }
    Ok(Decoded::new(Balance::usd().with_limits(limits)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = r#"
    {
      "five_hour": { "utilization": 25.0, "resets_at": "2025-11-15T20:00:00Z" },
      "seven_day": { "utilization": 60.0, "resets_at": "2025-11-20T08:00:00Z" },
      "seven_day_sonnet": null,
      "seven_day_opus": { "utilization": 12.5, "resets_at": "2025-11-20T08:00:00.500Z" },
      "extra_usage": { "is_enabled": true, "monthly_limit": 100.0, "used_credits": 12.5, "currency": "USD" }
    }"#;

    #[test]
    fn decodes_windows_and_extra_usage() {
        let decoded = decode(FIXTURE).unwrap();
        assert_eq!(decoded.balance.limits.len(), 4, "三个窗口 + 一条额外用量");

        let session = decoded.balance.limit("claude-session").unwrap();
        assert_eq!(session.remaining, Some(0.75));
        assert_eq!(
            session.window.as_ref().unwrap().cycle_id(),
            "session@1763236800"
        );
        assert_eq!(session.resets_at_ms, Some(1_763_236_800_000));

        let weekly = decoded.balance.limit("claude-weekly").unwrap();
        assert_eq!(weekly.remaining, Some(0.4));
        assert_eq!(weekly.window.as_ref().unwrap().kind, WindowKind::Weekly);

        let opus = decoded.balance.limit("claude-weekly-opus").unwrap();
        assert_eq!(opus.resets_at_ms, Some(1_763_625_600_500));

        let extra = decoded.balance.limit("claude-extra").unwrap();
        assert_eq!(extra.remaining, Some(0.875));
        assert_eq!(
            extra.unit.as_deref(),
            Some("currency"),
            "unit 是单位类别字面量，币种由 balance.currency 承载"
        );
        assert!(extra.window.is_none(), "额外用量无窗口");
    }

    #[test]
    fn extra_usage_unit_is_currency_literal_not_code() {
        // 币种代码出现在响应里也不能漏进 unit：unit 只表达「这是金额」，
        // 否则 UI 的 `unit === "currency"` 判断会失效，额外用量行会退化成 raw 数字。
        let body = r#"{"seven_day":{"utilization":1},"extra_usage":{"is_enabled":true,"monthly_limit":10,"used_credits":1,"currency":"CNY"}}"#;
        let decoded = decode(body).unwrap();
        assert_eq!(
            decoded
                .balance
                .limit("claude-extra")
                .unwrap()
                .unit
                .as_deref(),
            Some("currency")
        );
    }

    #[test]
    fn missing_windows_are_skipped_but_extra_disabled_is_ignored() {
        let body = r#"{"five_hour": null, "seven_day": {"utilization": 5, "resets_at": null},"extra_usage": {"is_enabled": false, "monthly_limit": 100, "used_credits": 1}}"#;
        let decoded = decode(body).unwrap();
        assert_eq!(decoded.balance.limits.len(), 1);
        let weekly = &decoded.balance.limits[0];
        assert_eq!(weekly.id, "claude-weekly");
        assert!(weekly.window.is_none(), "缺 resets_at 就没有窗口");
        assert!(decoded.balance.limit("claude-extra").is_none());
    }

    #[test]
    fn empty_response_is_invalid_not_zero() {
        let error = decode("{}").unwrap_err();
        assert_eq!(error.kind_str(), "invalid");
    }

    #[test]
    fn broken_json_is_invalid() {
        let error = decode("{not json").unwrap_err();
        assert_eq!(error.kind_str(), "invalid");
    }
}
