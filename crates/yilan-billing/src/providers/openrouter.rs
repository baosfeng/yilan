//! OpenRouter Key 额度解码 —— 纯函数，离线可测。
//!
//! `data.limit == null` → 无上限：单行「Key 额度」剩余 100% + 角标「无限制」（无金额）。
//! 否则余额 = `limit_remaining`，缺失用 `limit - usage` 兜底并钳到 ≥ 0，币种 USD。

use serde::Deserialize;
use yilan_core::billing::{Balance, PercentLimit};

use crate::decode::{invalid_json, Decoded};
use crate::error::DecodeError;

/// 无限制角标。
pub const UNLIMITED_BADGE: &str = "无限制";

#[derive(Debug, Default, Deserialize)]
struct KeyDto {
    #[serde(default)]
    limit: Option<f64>,
    #[serde(default)]
    limit_remaining: Option<f64>,
    #[serde(default)]
    usage: Option<f64>,
}

#[derive(Debug, Default, Deserialize)]
struct ResponseDto {
    #[serde(default)]
    data: Option<KeyDto>,
}

/// 解析 `GET /api/v1/key` 响应。
pub fn decode(body: &str) -> Result<Decoded, DecodeError> {
    let dto: ResponseDto = serde_json::from_str(body).map_err(|_| invalid_json("OpenRouter"))?;
    let key = dto
        .data
        .ok_or_else(|| DecodeError::invalid("响应里没有 data"))?;
    let Some(limit) = key.limit else {
        let limit =
            PercentLimit::new("key-limit", "Key 额度", Some(1.0)).with_badge(UNLIMITED_BADGE);
        return Ok(Decoded::new(Balance::usd().with_limits(vec![limit])));
    };
    if !limit.is_finite() || limit < 0.0 {
        return Err(DecodeError::invalid("limit 不是有效数字"));
    }
    let remaining = key
        .limit_remaining
        .filter(|value| value.is_finite())
        .unwrap_or_else(|| limit - key.usage.unwrap_or(0.0));
    if !remaining.is_finite() {
        return Err(DecodeError::invalid("limit_remaining 不是有效数字"));
    }
    Ok(Decoded::new(
        Balance::usd().with_purchased(Some(remaining.max(0.0))),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn null_limit_means_unlimited() {
        let decoded =
            decode(r#"{"data":{"limit":null,"limit_remaining":null,"usage":3.5}}"#).unwrap();
        assert_eq!(decoded.balance.purchased, None);
        let limit = &decoded.balance.limits[0];
        assert_eq!(limit.id, "key-limit");
        assert_eq!(limit.remaining, Some(1.0));
        assert_eq!(limit.badge.as_deref(), Some(UNLIMITED_BADGE));
    }

    #[test]
    fn limit_remaining_wins_then_falls_back_to_limit_minus_usage() {
        let explicit =
            decode(r#"{"data":{"limit":100,"limit_remaining":42.5,"usage":57.5}}"#).unwrap();
        assert_eq!(explicit.balance.purchased, Some(42.5));

        let fallback = decode(r#"{"data":{"limit":100,"usage":57.5}}"#).unwrap();
        assert_eq!(fallback.balance.purchased, Some(42.5));

        let clamped = decode(r#"{"data":{"limit":10,"usage":25}}"#).unwrap();
        assert_eq!(clamped.balance.purchased, Some(0.0), "余额钳到 ≥0");
    }

    #[test]
    fn missing_data_or_broken_json_is_invalid() {
        assert_eq!(decode("{}").unwrap_err().kind_str(), "invalid");
        assert_eq!(decode("{oops").unwrap_err().kind_str(), "invalid");
        assert_eq!(
            decode(r#"{"data":{"limit":-1}}"#).unwrap_err().kind_str(),
            "invalid"
        );
    }
}
