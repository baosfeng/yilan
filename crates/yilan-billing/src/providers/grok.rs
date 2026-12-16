//! Grok 额度解码（`GET https://cli-chat-proxy.grok.com/v1/billing?format=credits`）—— 纯函数，离线可测。
//!
//! 端点 / 认证 / 响应形状来自 OpenUsage `Providers/Grok/GrokUsageClient.swift` + `GrokUsageMapper.swift`。
//! 认证：`Authorization: Bearer <access token>` + `X-XAI-Token-Auth: xai-grok-cli`（Grok CLI 的 OAuth token，
//! **非公开端点**，真实凭据未验证）。
//!
//! `config.creditUsagePercent` 是**已用**百分比；proto-JSON 会省略零值字段：缺字段 = 0，
//! 字段存在但不是数字 = `invalid`（不能猜）。`currentPeriod.type` 只有 `USAGE_PERIOD_TYPE_WEEKLY` 有已取证语义；
//! 周期时长由 `end - start` 得出，`end` 是重置时刻。

use serde::Deserialize;
use serde_json::Value;
use yilan_core::billing::{
    remaining_from_used_percent, Balance, PercentLimit, QuotaWindow, WindowKind,
};

use crate::decode::{invalid_json, parse_rfc3339_ms, Decoded};
use crate::error::DecodeError;

#[derive(Debug, Default, Deserialize)]
struct PeriodDto {
    #[serde(default, rename = "type")]
    kind: Option<String>,
    #[serde(default)]
    start: Option<String>,
    #[serde(default)]
    end: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct ConfigDto {
    #[serde(default, rename = "currentPeriod")]
    current_period: Option<PeriodDto>,
    #[serde(default, rename = "creditUsagePercent")]
    credit_usage_percent: Option<Value>,
    #[serde(default, rename = "onDemandCap")]
    on_demand_cap: Option<Value>,
}

#[derive(Debug, Default, Deserialize)]
struct ResponseDto {
    #[serde(default)]
    config: Option<ConfigDto>,
}

/// 解析 `GET /v1/billing?format=credits` 响应。
pub fn decode(body: &str) -> Result<Decoded, DecodeError> {
    let dto: ResponseDto = serde_json::from_str(body).map_err(|_| invalid_json("Grok"))?;
    let config = dto
        .config
        .ok_or_else(|| DecodeError::invalid("Grok 响应缺少 config"))?;
    let period = config
        .current_period
        .ok_or_else(|| DecodeError::invalid("Grok 响应缺少 currentPeriod"))?;
    let kind = period
        .kind
        .as_deref()
        .ok_or_else(|| DecodeError::invalid("Grok 响应缺少 currentPeriod.type"))?;
    if kind != "USAGE_PERIOD_TYPE_WEEKLY" {
        return Err(DecodeError::invalid("Grok 返回了未取证的周期类型"));
    }
    let start_ms = period
        .start
        .as_deref()
        .and_then(parse_rfc3339_ms)
        .ok_or_else(|| DecodeError::invalid("Grok 的周期开始时间无法解析"))?;
    let end_ms = period
        .end
        .as_deref()
        .and_then(parse_rfc3339_ms)
        .ok_or_else(|| DecodeError::invalid("Grok 的周期结束时间无法解析"))?;
    if end_ms <= start_ms {
        return Err(DecodeError::invalid("Grok 的周期结束时间早于开始时间"));
    }
    let used_percent = number_or_zero(config.credit_usage_percent.as_ref(), "creditUsagePercent")?;
    validate_on_demand_cap(config.on_demand_cap.as_ref())?;

    let duration_secs = ((end_ms - start_ms) / 1_000).max(1);
    let window_kind = WindowKind::from_secs(duration_secs);
    let window = QuotaWindow::new(window_kind, duration_secs, end_ms);
    let limit = PercentLimit::new(
        "grok-weekly",
        window.title(),
        remaining_from_used_percent(Some(used_percent)),
    )
    .with_resets(Some(end_ms))
    .with_window(Some(window));
    Ok(Decoded::new(Balance::usd().with_limits(vec![limit])))
}

/// proto-JSON 省略零值字段：缺字段 = 0；存在但非数字 = invalid。
fn number_or_zero(value: Option<&Value>, field: &str) -> Result<f64, DecodeError> {
    match value {
        None | Some(Value::Null) => Ok(0.0),
        Some(Value::Number(number)) => number
            .as_f64()
            .filter(|value| value.is_finite())
            .ok_or_else(|| DecodeError::invalid(format!("Grok 的 {field} 不是有效数字"))),
        Some(_) => Err(DecodeError::invalid(format!("Grok 的 {field} 不是数字"))),
    }
}

/// `onDemandCap.val` 是「分」；OpenUsage 要求它可转成整数（超大值视为接口变更）。
fn validate_on_demand_cap(value: Option<&Value>) -> Result<(), DecodeError> {
    let Some(value) = value else {
        return Ok(());
    };
    if value.is_null() {
        return Ok(());
    }
    let object = value
        .as_object()
        .ok_or_else(|| DecodeError::invalid("Grok 的 onDemandCap 不是对象"))?;
    let Some(cap) = object.get("val") else {
        return Ok(());
    };
    if cap.is_null() {
        return Ok(());
    }
    let cents = cap
        .as_f64()
        .filter(|value| value.is_finite())
        .ok_or_else(|| DecodeError::invalid("Grok 的 onDemandCap.val 不是数字"))?;
    if cents.fract() != 0.0 || cents.abs() > i64::MAX as f64 {
        return Err(DecodeError::invalid("Grok 的 onDemandCap.val 超出范围"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = r#"{
      "config": {
        "currentPeriod": {
          "type": "USAGE_PERIOD_TYPE_WEEKLY",
          "start": "2026-06-30T21:36:52.140114+00:00",
          "end": "2026-07-07T21:36:52.140114+00:00"
        },
        "creditUsagePercent": 99,
        "onDemandCap": { "val": 2500 }
      }
    }"#;

    fn response(
        percent: Option<&str>,
        on_demand_cap: Option<&str>,
        start: &str,
        end: &str,
    ) -> String {
        let mut config = format!(
            r#"{{"currentPeriod":{{"type":"USAGE_PERIOD_TYPE_WEEKLY","start":"{start}","end":"{end}"}}"#
        );
        if let Some(value) = percent {
            config.push_str(&format!(r#","creditUsagePercent":{value}"#));
        }
        if let Some(value) = on_demand_cap {
            config.push_str(&format!(r#","onDemandCap":{value}"#));
        }
        config.push('}');
        format!(r#"{{"config":{config}}}"#)
    }

    #[test]
    fn decodes_weekly_window_with_remaining_direction() {
        let decoded = decode(FIXTURE).unwrap();
        assert_eq!(decoded.balance.limits.len(), 1);
        let weekly = decoded.balance.limit("grok-weekly").unwrap();
        assert_eq!(weekly.title, "每周");
        // 99% 已用 → 剩余 1%（不是 99%）。
        assert!((weekly.remaining.unwrap() - 0.01).abs() < 1e-9);
        let window = weekly.window.as_ref().unwrap();
        assert_eq!(window.kind, WindowKind::Weekly);
        assert_eq!(window.duration_secs, 604_800);
        let end_ms = parse_rfc3339_ms("2026-07-07T21:36:52.140114+00:00").unwrap();
        assert_eq!(weekly.resets_at_ms, Some(end_ms));
        assert_eq!(window.resets_at_ms, end_ms);
    }

    #[test]
    fn absent_zero_valued_fields_decode_as_zero() {
        let body = response(None, None, "2026-06-30T21:36:52Z", "2026-07-07T21:36:52Z");
        let decoded = decode(&body).unwrap();
        assert_eq!(decoded.balance.limits[0].remaining, Some(1.0));
        let no_cap = response(
            Some("50"),
            None,
            "2026-06-30T21:36:52Z",
            "2026-07-07T21:36:52Z",
        );
        let decoded = decode(&no_cap).unwrap();
        assert_eq!(decoded.balance.limits[0].remaining, Some(0.5));
    }

    #[test]
    fn rejects_non_numeric_and_out_of_range_fields() {
        let start = "2026-06-30T21:36:52Z";
        let end = "2026-07-07T21:36:52Z";
        for body in [
            response(Some("\"high\""), None, start, end),
            response(None, Some("\"lots\""), start, end),
            response(None, Some(r#"{"val":"lots"}"#), start, end),
            response(None, Some(r#"{"val":1e300}"#), start, end),
            response(Some("true"), None, start, end),
        ] {
            assert_eq!(decode(&body).unwrap_err().kind_str(), "invalid", "{body}");
        }
    }

    #[test]
    fn rejects_reversed_period_and_missing_config() {
        let reversed = response(
            Some("20"),
            None,
            "2026-07-07T21:36:52+00:00",
            "2026-06-30T21:36:52+00:00",
        );
        assert_eq!(decode(&reversed).unwrap_err().kind_str(), "invalid");
        for body in [
            "{}",
            r#"{"config":{}}"#,
            r#"{"config":{"currentPeriod":{}}}"#,
            "not json",
            r#"{"config":{"currentPeriod":{"type":"USAGE_PERIOD_TYPE_WEEKLY","start":"bad","end":"2026-07-07T21:36:52Z"}}}}"#,
            r#"{"config":{"currentPeriod":{"type":"USAGE_PERIOD_TYPE_MONTHLY","start":"2026-06-30T21:36:52Z","end":"2026-07-07T21:36:52Z"}}}}"#,
        ] {
            assert_eq!(decode(body).unwrap_err().kind_str(), "invalid", "{body}");
        }
    }
}
