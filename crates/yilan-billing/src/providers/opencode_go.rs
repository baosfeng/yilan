//! OpenCode Go 额度解码 —— 纯函数，离线可测。
//!
//! 新形态 `usage.{rolling,weekly,monthly}`；旧形态顶层平铺 + `rollingUsage/weeklyUsage/monthlyUsage`，
//! 两处都试（契约标注「未取证」，因此按防御式实现）。
//! 每窗口 `percent`（新，已用）/ `usagePercent`（旧）+ `resetsAt`（RFC3339）/ `resetInSec`（相对秒）+ `status`。
//! `status == "rate-limited"` → 剩余强制 0 + 角标「已限流」。

use serde::Deserialize;
use yilan_core::billing::{
    remaining_from_used_percent, Balance, PercentLimit, QuotaWindow, WindowKind,
};

use crate::decode::{invalid_json, parse_rfc3339_ms, Decoded, RelativeReset};
use crate::error::DecodeError;

/// 限流角标。
pub const RATE_LIMITED_BADGE: &str = "已限流";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Rolling,
    Weekly,
    Monthly,
}

const WINDOWS: [(Kind, &str, &str, i64, WindowKind); 3] = [
    (
        Kind::Rolling,
        "window:rolling",
        "5 小时",
        18_000,
        WindowKind::Session,
    ),
    (
        Kind::Weekly,
        "window:weekly",
        "每周",
        604_800,
        WindowKind::Weekly,
    ),
    (
        Kind::Monthly,
        "window:monthly",
        "每月",
        2_592_000,
        WindowKind::Monthly,
    ),
];

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WindowDto {
    #[serde(default)]
    percent: Option<f64>,
    #[serde(default)]
    usage_percent: Option<f64>,
    #[serde(default)]
    resets_at: Option<String>,
    #[serde(default)]
    reset_in_sec: Option<f64>,
    #[serde(default)]
    status: Option<String>,
}

impl WindowDto {
    fn used_percent(&self) -> Option<f64> {
        self.percent.or(self.usage_percent)
    }

    fn is_rate_limited(&self) -> bool {
        self.status.as_deref() == Some("rate-limited")
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ScopeDto {
    #[serde(default)]
    rolling: Option<WindowDto>,
    #[serde(default)]
    rolling_usage: Option<WindowDto>,
    #[serde(default)]
    weekly: Option<WindowDto>,
    #[serde(default)]
    weekly_usage: Option<WindowDto>,
    #[serde(default)]
    monthly: Option<WindowDto>,
    #[serde(default)]
    monthly_usage: Option<WindowDto>,
}

impl ScopeDto {
    fn window(&self, kind: Kind) -> Option<&WindowDto> {
        match kind {
            Kind::Rolling => self.rolling.as_ref().or(self.rolling_usage.as_ref()),
            Kind::Weekly => self.weekly.as_ref().or(self.weekly_usage.as_ref()),
            Kind::Monthly => self.monthly.as_ref().or(self.monthly_usage.as_ref()),
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ResponseDto {
    #[serde(default)]
    usage: Option<ScopeDto>,
    #[serde(default)]
    rolling: Option<WindowDto>,
    #[serde(default)]
    rolling_usage: Option<WindowDto>,
    #[serde(default)]
    weekly: Option<WindowDto>,
    #[serde(default)]
    weekly_usage: Option<WindowDto>,
    #[serde(default)]
    monthly: Option<WindowDto>,
    #[serde(default)]
    monthly_usage: Option<WindowDto>,
}

impl ResponseDto {
    fn window(&self, kind: Kind) -> Option<&WindowDto> {
        self.usage
            .as_ref()
            .and_then(|scope| scope.window(kind))
            .or_else(|| match kind {
                Kind::Rolling => self.rolling.as_ref().or(self.rolling_usage.as_ref()),
                Kind::Weekly => self.weekly.as_ref().or(self.weekly_usage.as_ref()),
                Kind::Monthly => self.monthly.as_ref().or(self.monthly_usage.as_ref()),
            })
    }
}

/// 解析 `GET /zen/go/v1/usage` 响应。
pub fn decode(body: &str) -> Result<Decoded, DecodeError> {
    let dto: ResponseDto = serde_json::from_str(body).map_err(|_| invalid_json("OpenCode Go"))?;
    let mut limits = Vec::new();
    let mut relative = Vec::new();

    for (kind, id, title, duration, window_kind) in WINDOWS {
        let Some(window) = dto.window(kind) else {
            continue;
        };
        let Some(used) = window.used_percent() else {
            continue;
        };
        let resets_at_ms = window.resets_at.as_deref().and_then(parse_rfc3339_ms);
        let quota_window = resets_at_ms.map(|ms| QuotaWindow::new(window_kind, duration, ms));
        let remaining = if window.is_rate_limited() {
            Some(0.0)
        } else {
            remaining_from_used_percent(Some(used))
        };
        let mut limit = PercentLimit::new(id, title, remaining)
            .with_resets(resets_at_ms)
            .with_window(quota_window);
        if window.is_rate_limited() {
            limit = limit.with_badge(RATE_LIMITED_BADGE);
        }
        limits.push(limit);

        if resets_at_ms.is_none() {
            if let Some(after_secs) = window.reset_in_sec.filter(|value| *value > 0.0) {
                relative.push(RelativeReset {
                    limit_id: id.to_string(),
                    after_secs: after_secs.round() as i64,
                    duration_secs: Some(duration),
                    kind: Some(window_kind),
                });
            }
        }
    }

    if limits.is_empty() {
        return Err(DecodeError::invalid("响应里没有额度窗口（接口可能已变更）"));
    }
    let mut decoded = Decoded::new(Balance::usd().with_limits(limits));
    decoded.relative_resets = relative;
    Ok(decoded)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_new_nested_form() {
        let body = r#"
        {"usage":{
          "rolling":{"percent":10,"resetsAt":"2025-11-15T20:00:00Z","status":"ok"},
          "weekly":{"percent":40,"resetsAt":"2025-11-20T08:00:00Z"},
          "monthly":{"percent":80,"resetsAt":"2025-12-01T00:00:00Z","status":"rate-limited"}
        }}"#;
        let decoded = decode(body).unwrap();
        assert_eq!(decoded.balance.limits.len(), 3);
        let rolling = decoded.balance.limit("window:rolling").unwrap();
        assert_eq!(rolling.remaining, Some(0.9));
        assert_eq!(rolling.title, "5 小时");
        assert_eq!(rolling.window.as_ref().unwrap().duration_secs, 18_000);

        let monthly = decoded.balance.limit("window:monthly").unwrap();
        assert_eq!(monthly.remaining, Some(0.0), "rate-limited 强制 0");
        assert_eq!(monthly.badge.as_deref(), Some(RATE_LIMITED_BADGE));
    }

    #[test]
    fn decodes_old_flat_form_with_relative_reset() {
        let body = r#"{"rollingUsage":{"usagePercent":25,"resetInSec":3600},"weeklyUsage":{"usagePercent":50}}"#;
        let decoded = decode(body).unwrap();
        assert_eq!(
            decoded.balance.limit("window:rolling").unwrap().remaining,
            Some(0.75)
        );
        assert_eq!(decoded.relative_resets.len(), 1);
        assert_eq!(decoded.relative_resets[0].after_secs, 3_600);

        let resolved = decoded.resolve_relative_resets(1_000_000);
        let rolling = resolved.balance.limit("window:rolling").unwrap();
        assert_eq!(rolling.resets_at_ms, Some(1_000_000 + 3_600_000));
        assert_eq!(rolling.window.as_ref().unwrap().kind, WindowKind::Session);
    }

    #[test]
    fn preferred_new_form_over_old_on_same_window() {
        let body = r#"{"usage":{"rolling":{"percent":10}},"rollingUsage":{"usagePercent":90}}"#;
        let decoded = decode(body).unwrap();
        assert_eq!(
            decoded.balance.limit("window:rolling").unwrap().remaining,
            Some(0.9)
        );
    }

    #[test]
    fn empty_or_broken_payload_is_invalid() {
        assert_eq!(decode("{}").unwrap_err().kind_str(), "invalid");
        assert_eq!(decode("{oops").unwrap_err().kind_str(), "invalid");
    }
}
