//! Codex（OpenAI 订阅额度）解码 —— 纯函数，离线可测。
//!
//! `used_percent` 是**已用**百分比；`reset_at` 是 epoch 秒，`reset_after_seconds` 是相对秒
//! （decode 时没有时钟，先记入 `relative_resets`，由调用方折算）。
//! `limit_reached == true` → 所有窗口剩余强制 0 并加角标「已限流」。

use serde::Deserialize;
use yilan_core::billing::{remaining_from_used_percent, Balance, PercentLimit, QuotaWindow};

use crate::decode::{epoch_to_ms, invalid_json, Decoded, RelativeReset};
use crate::error::DecodeError;

/// 限流角标。
pub const RATE_LIMITED_BADGE: &str = "已限流";

#[derive(Clone, Debug, Default, Deserialize)]
struct WindowDto {
    #[serde(default)]
    used_percent: Option<f64>,
    #[serde(default)]
    limit_window_seconds: Option<f64>,
    #[serde(default)]
    reset_after_seconds: Option<f64>,
    #[serde(default)]
    reset_at: Option<f64>,
}

#[derive(Debug, Default, Deserialize)]
struct RateLimitDto {
    #[serde(default)]
    limit_reached: Option<bool>,
    #[serde(default)]
    primary_window: Option<WindowDto>,
    #[serde(default)]
    secondary_window: Option<WindowDto>,
}

#[derive(Debug, Default, Deserialize)]
struct AdditionalDto {
    #[serde(default)]
    limit_name: Option<String>,
    /// 契约给的嵌套形态。
    #[serde(default)]
    primary_window: Option<WindowDto>,
    /// 未取证的平铺形态，一并兼容。
    #[serde(default)]
    rate_limit: Option<WindowDto>,
    #[serde(default)]
    used_percent: Option<f64>,
    #[serde(default)]
    limit_window_seconds: Option<f64>,
    #[serde(default)]
    reset_after_seconds: Option<f64>,
    #[serde(default)]
    reset_at: Option<f64>,
}

impl AdditionalDto {
    fn window(&self) -> Option<WindowDto> {
        self.primary_window
            .clone()
            .or_else(|| self.rate_limit.clone())
            .or_else(|| {
                self.used_percent.map(|used| WindowDto {
                    used_percent: Some(used),
                    limit_window_seconds: self.limit_window_seconds,
                    reset_after_seconds: self.reset_after_seconds,
                    reset_at: self.reset_at,
                })
            })
    }
}

#[derive(Debug, Default, Deserialize)]
struct ResponseDto {
    #[serde(default)]
    rate_limit: Option<RateLimitDto>,
    #[serde(default)]
    additional_rate_limits: Option<Vec<AdditionalDto>>,
}

/// 解析 `GET /backend-api/wham/usage` 响应。
pub fn decode(body: &str) -> Result<Decoded, DecodeError> {
    let dto: ResponseDto = serde_json::from_str(body).map_err(|_| invalid_json("Codex"))?;
    let Some(rate_limit) = dto.rate_limit else {
        return Err(DecodeError::invalid("响应里没有额度窗口（接口可能已变更）"));
    };
    let limited = rate_limit.limit_reached == Some(true);
    let mut limits = Vec::new();
    let mut relative = Vec::new();

    if let Some(window) = rate_limit.primary_window.as_ref() {
        push_window(
            &mut limits,
            &mut relative,
            "codex-session",
            "5 小时",
            window,
            limited,
            None,
        );
    }
    if let Some(window) = rate_limit.secondary_window.as_ref() {
        push_window(
            &mut limits,
            &mut relative,
            "codex-weekly",
            "每周",
            window,
            limited,
            None,
        );
    }
    for (index, extra) in dto.additional_rate_limits.iter().flatten().enumerate() {
        let Some(window) = extra.window() else {
            continue;
        };
        let name = extra
            .limit_name
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty());
        let id = match name {
            Some(name) => format!("codex-extra-{}", slug(name)),
            None => format!("codex-extra-{index}"),
        };
        let title = name.unwrap_or("附加限额");
        push_window(
            &mut limits,
            &mut relative,
            &id,
            title,
            &window,
            limited,
            Some(title),
        );
    }

    if limits.is_empty() {
        return Err(DecodeError::invalid("响应里没有额度窗口（接口可能已变更）"));
    }
    let mut decoded = Decoded::new(Balance::usd().with_limits(limits));
    decoded.relative_resets = relative;
    Ok(decoded)
}

#[allow(clippy::too_many_arguments)]
fn push_window(
    limits: &mut Vec<PercentLimit>,
    relative: &mut Vec<RelativeReset>,
    id: &str,
    fallback_title: &str,
    window: &WindowDto,
    limited: bool,
    title_override: Option<&str>,
) {
    let Some(used) = window.used_percent else {
        return;
    };
    let duration = window.limit_window_seconds.filter(|value| *value > 0.0);
    let resets_at_ms = window.reset_at.and_then(epoch_to_ms);
    let quota_window = duration
        .zip(resets_at_ms)
        .map(|(duration, ms)| QuotaWindow::from_secs(duration as i64, ms));
    let title = match title_override {
        Some(name) => name.to_string(),
        None => quota_window
            .as_ref()
            .map(QuotaWindow::title)
            .unwrap_or_else(|| fallback_title.to_string()),
    };
    let remaining = if limited {
        Some(0.0)
    } else {
        remaining_from_used_percent(Some(used))
    };
    let mut limit = PercentLimit::new(id, title, remaining)
        .with_resets(resets_at_ms)
        .with_window(quota_window);
    if limited {
        limit = limit.with_badge(RATE_LIMITED_BADGE);
    }
    limits.push(limit);

    if resets_at_ms.is_none() {
        if let Some(after_secs) = window.reset_after_seconds.filter(|value| *value > 0.0) {
            relative.push(RelativeReset {
                limit_id: id.to_string(),
                after_secs: after_secs.round() as i64,
                duration_secs: duration.map(|value| value as i64),
                kind: None,
            });
        }
    }
}

/// 名称 → slug（附加限额 id 用）。
fn slug(raw: &str) -> String {
    let mut result = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            result.push(ch.to_ascii_lowercase());
        } else if !result.ends_with('-') && !result.is_empty() {
            result.push('-');
        }
    }
    while result.ends_with('-') {
        result.pop();
    }
    if result.is_empty() {
        "limit".to_string()
    } else {
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use yilan_core::billing::WindowKind;

    const FIXTURE: &str = r#"
    {
      "plan_type": "plus",
      "rate_limit": {
        "limit_reached": false,
        "primary_window": { "used_percent": 10.0, "limit_window_seconds": 18000, "reset_at": 1763236800 },
        "secondary_window": { "used_percent": 40.0, "limit_window_seconds": 604800, "reset_at": 1763236800 }
      },
      "additional_rate_limits": [
        { "limit_name": "Codex Spark", "primary_window": { "used_percent": 50.0, "limit_window_seconds": 604800, "reset_at": 1763236800 } }
      ]
    }"#;

    #[test]
    fn decodes_primary_secondary_and_additional() {
        let decoded = decode(FIXTURE).unwrap();
        assert_eq!(decoded.balance.limits.len(), 3);
        let primary = decoded.balance.limit("codex-session").unwrap();
        assert_eq!(primary.remaining, Some(0.9));
        assert_eq!(primary.title, "5 小时");
        assert_eq!(primary.window.as_ref().unwrap().kind, WindowKind::Session);
        assert_eq!(
            decoded.balance.limit("codex-weekly").unwrap().remaining,
            Some(0.6)
        );
        let extra = decoded.balance.limit("codex-extra-codex-spark").unwrap();
        assert_eq!(extra.title, "Codex Spark");
        assert_eq!(extra.remaining, Some(0.5));
    }

    #[test]
    fn limit_reached_forces_zero_and_badge() {
        let body = r#"{"rate_limit":{"limit_reached":true,"primary_window":{"used_percent":10,"limit_window_seconds":18000,"reset_at":1763236800}}}"#;
        let decoded = decode(body).unwrap();
        let limit = &decoded.balance.limits[0];
        assert_eq!(limit.remaining, Some(0.0));
        assert_eq!(limit.badge.as_deref(), Some(RATE_LIMITED_BADGE));
    }

    #[test]
    fn relative_reset_is_deferred_to_caller() {
        let body =
            r#"{"rate_limit":{"primary_window":{"used_percent":10,"reset_after_seconds":3600}}}"#;
        let decoded = decode(body).unwrap();
        assert_eq!(decoded.relative_resets.len(), 1);
        assert_eq!(decoded.relative_resets[0].after_secs, 3_600);
        let resolved = decoded.resolve_relative_resets(1_000_000);
        assert_eq!(
            resolved
                .balance
                .limit("codex-session")
                .unwrap()
                .resets_at_ms,
            Some(1_000_000 + 3_600_000)
        );
    }

    #[test]
    fn broken_or_empty_payload_is_invalid() {
        assert_eq!(decode("{oops").unwrap_err().kind_str(), "invalid");
        assert_eq!(decode("{}").unwrap_err().kind_str(), "invalid");
        assert_eq!(
            decode("{\"rate_limit\":{}}").unwrap_err().kind_str(),
            "invalid"
        );
    }
}
