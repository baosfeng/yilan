//! Ollama 余额与用量解码 —— 纯函数，离线可测。
//!
//! ⚠️ **方向锁定**：`included.session.remaining_percent` / `included.weekly.remaining_percent`
//! 是**剩余**百分比，不是已用；直接 `/100`，**不要**做 `1 - x`。
//! 契约「未取证」第 5 条点名这个字段只在代码里出现过，方向错了会静默算错一倍，
//! 所以 `remaining_percent_direction_is_remaining` 这条单测专门锁方向。
//!
//! 这两个遗留窗口没有窗口时长 → `window = None`（只有重置时刻）。

use serde::Deserialize;
use yilan_core::billing::{Balance, IncludedBalance, PercentLimit, Period};

use crate::decode::{
    invalid_json, parse_rfc3339_ms, Decoded, Usage, UsageBucket, UsageGroup, UsageMetrics,
};
use crate::error::DecodeError;

#[derive(Debug, Default, Deserialize)]
struct PeriodDto {
    #[serde(default)]
    from: Option<String>,
    #[serde(default)]
    until: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct LegacyPercentDto {
    #[serde(default)]
    remaining_percent: Option<f64>,
    #[serde(default)]
    resets_at: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct IncludedDto {
    #[serde(default)]
    balance_usd: Option<f64>,
    #[serde(default)]
    allowance_usd: Option<f64>,
    #[serde(default)]
    period: Option<PeriodDto>,
    #[serde(default)]
    session: Option<LegacyPercentDto>,
    #[serde(default)]
    weekly: Option<LegacyPercentDto>,
}

#[derive(Debug, Default, Deserialize)]
struct PurchasedDto {
    #[serde(default)]
    balance_usd: Option<f64>,
}

#[derive(Debug, Default, Deserialize)]
struct BalanceDto {
    #[serde(default)]
    included: Option<IncludedDto>,
    #[serde(default)]
    purchased: Option<PurchasedDto>,
}

/// 解析 `GET /api/balance` 响应。
pub fn decode_balance(body: &str) -> Result<Decoded, DecodeError> {
    let dto: BalanceDto = serde_json::from_str(body).map_err(|_| invalid_json("Ollama"))?;
    let mut limits = Vec::new();
    let mut included = None;

    if let Some(raw) = dto.included.as_ref() {
        if let (Some(remaining), Some(allowance)) = (raw.balance_usd, raw.allowance_usd) {
            let period = raw.period.as_ref().and_then(|period| {
                let start = period.from.as_deref().and_then(parse_rfc3339_ms)?;
                let end = period.until.as_deref().and_then(parse_rfc3339_ms)?;
                Some(Period::new(start, end))
            });
            included = Some(IncludedBalance::new(remaining, allowance, period));
        }
        if let Some(session) = raw.session.as_ref() {
            push_legacy_limit(&mut limits, "session", "会话", session);
        }
        if let Some(weekly) = raw.weekly.as_ref() {
            push_legacy_limit(&mut limits, "weekly", "每周", weekly);
        }
    }

    let purchased = dto
        .purchased
        .as_ref()
        .and_then(|purchased| purchased.balance_usd);
    if included.is_none() && purchased.is_none() && limits.is_empty() {
        return Err(DecodeError::invalid("响应里没有余额字段"));
    }
    let balance = Balance::usd()
        .with_included(included)
        .with_purchased(purchased)
        .with_limits(limits);
    Ok(Decoded::new(balance))
}

fn push_legacy_limit(
    limits: &mut Vec<PercentLimit>,
    id: &str,
    title: &str,
    raw: &LegacyPercentDto,
) {
    let Some(percent) = raw
        .remaining_percent
        .filter(|value| value.is_finite() && *value >= 0.0)
    else {
        return;
    };
    // 剩余百分比 → 剩余比例（不要再做 1 - x）
    let remaining = Some((percent / 100.0).clamp(0.0, 1.0));
    let resets_at_ms = raw.resets_at.as_deref().and_then(parse_rfc3339_ms);
    // 契约：无窗口时长 → window = null（只有重置时刻）
    limits.push(PercentLimit::new(id, title, remaining).with_resets(resets_at_ms));
}

#[derive(Debug, Default, Deserialize)]
struct GroupDto {
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    request_count: Option<u64>,
    #[serde(default)]
    usage_usd: Option<f64>,
    #[serde(default)]
    input_tokens: Option<u64>,
    #[serde(default)]
    cached_input_tokens: Option<u64>,
    #[serde(default)]
    output_tokens: Option<u64>,
}

impl GroupDto {
    fn into_group(self) -> UsageGroup {
        UsageGroup {
            model: self.model.unwrap_or_else(|| "—".to_string()),
            request_count: self.request_count.unwrap_or(0),
            usage_usd: self.usage_usd,
            input_tokens: self.input_tokens,
            cached_input_tokens: self.cached_input_tokens,
            output_tokens: self.output_tokens,
        }
    }
}

#[derive(Debug, Default, Deserialize)]
struct MetricsDto {
    #[serde(default)]
    request_count: Option<u64>,
    #[serde(default)]
    usage_usd: Option<f64>,
    #[serde(default)]
    input_tokens: Option<u64>,
    #[serde(default)]
    cached_input_tokens: Option<u64>,
    #[serde(default)]
    output_tokens: Option<u64>,
    #[serde(default)]
    groups: Option<Vec<GroupDto>>,
}

impl MetricsDto {
    fn into_metrics(self) -> (UsageMetrics, Vec<UsageGroup>) {
        let groups = self
            .groups
            .unwrap_or_default()
            .into_iter()
            .map(GroupDto::into_group)
            .collect();
        (
            UsageMetrics {
                request_count: self.request_count.unwrap_or(0),
                usage_usd: self.usage_usd,
                input_tokens: self.input_tokens,
                cached_input_tokens: self.cached_input_tokens,
                output_tokens: self.output_tokens,
                other: 0.0,
            },
            groups,
        )
    }
}

#[derive(Debug, Default, Deserialize)]
struct BucketDto {
    #[serde(default)]
    from: Option<String>,
    #[serde(default)]
    until: Option<String>,
    #[serde(default)]
    partial: Option<bool>,
    #[serde(default)]
    metrics: Option<MetricsDto>,
    #[serde(default)]
    groups: Option<Vec<GroupDto>>,
}

#[derive(Debug, Default, Deserialize)]
struct UsageDto {
    #[serde(default)]
    range: Option<String>,
    #[serde(default)]
    granularity: Option<String>,
    #[serde(default)]
    from: Option<String>,
    #[serde(default)]
    until: Option<String>,
    #[serde(default)]
    totals: Option<MetricsDto>,
    #[serde(default)]
    buckets: Option<Vec<BucketDto>>,
}

/// 解析 `GET /api/usage?range=&group_by=model` 响应。
pub fn decode_usage(body: &str, requested_range: &str) -> Result<Usage, DecodeError> {
    let dto: UsageDto = serde_json::from_str(body).map_err(|_| invalid_json("Ollama 用量"))?;
    let from_ms = dto
        .from
        .as_deref()
        .and_then(parse_rfc3339_ms)
        .ok_or_else(|| DecodeError::invalid("时间范围无法解析（from）"))?;
    let until_ms = dto
        .until
        .as_deref()
        .and_then(parse_rfc3339_ms)
        .ok_or_else(|| DecodeError::invalid("时间范围无法解析（until）"))?;
    let granularity = if dto.granularity.as_deref() == Some("hour") {
        "hour"
    } else {
        "day"
    };

    let (totals, groups) = dto.totals.map(MetricsDto::into_metrics).unwrap_or_default();
    let mut buckets = Vec::new();
    for bucket in dto.buckets.unwrap_or_default() {
        let bucket_from = bucket.from.as_deref().and_then(parse_rfc3339_ms);
        let bucket_until = bucket.until.as_deref().and_then(parse_rfc3339_ms);
        let (Some(bucket_from), Some(bucket_until)) = (bucket_from, bucket_until) else {
            continue;
        };
        let (metrics, bucket_groups) = bucket
            .metrics
            .map(MetricsDto::into_metrics)
            .unwrap_or_default();
        let bucket_groups = if bucket_groups.is_empty() {
            bucket
                .groups
                .unwrap_or_default()
                .into_iter()
                .map(GroupDto::into_group)
                .collect()
        } else {
            bucket_groups
        };
        buckets.push(UsageBucket {
            from_ms: bucket_from,
            until_ms: bucket_until,
            partial: bucket.partial.unwrap_or(false),
            metrics,
            groups: bucket_groups,
        });
    }

    Ok(Usage {
        range: dto.range.unwrap_or_else(|| requested_range.to_string()),
        granularity: granularity.to_string(),
        from_ms,
        until_ms,
        totals,
        groups,
        buckets,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const BALANCE: &str = r#"
    {
      "included": {
        "balance_usd": 3.2,
        "allowance_usd": 10.0,
        "period": { "from": "2025-11-01T00:00:00Z", "until": "2025-12-01T00:00:00Z" },
        "session": { "remaining_percent": 40.0, "resets_at": "2025-11-15T20:00:00Z" },
        "weekly": { "remaining_percent": 75.0, "resets_at": "2025-11-20T08:00:00Z" }
      },
      "purchased": { "balance_usd": 5.0 }
    }"#;

    #[test]
    fn remaining_percent_direction_is_remaining() {
        // ⚠️ 契约「未取证」第 5 条：这个字段是「剩余」不是「已用」。
        // 若官方改口径，这条测试会立刻红，避免静默算错一倍。
        let decoded = decode_balance(BALANCE).unwrap();
        let session = decoded.balance.limit("session").unwrap();
        assert_eq!(session.remaining, Some(0.4), "40% 剩余 → 0.4，不是 0.6");
        assert!(session.window.is_none(), "遗留窗口无时长");
        assert_eq!(session.resets_at_ms, Some(1_763_236_800_000));
        let weekly = decoded.balance.limit("weekly").unwrap();
        assert_eq!(weekly.remaining, Some(0.75));
    }

    #[test]
    fn included_allowance_and_purchased() {
        let decoded = decode_balance(BALANCE).unwrap();
        let included = decoded.balance.included.as_ref().unwrap();
        assert_eq!(included.remaining, 3.2);
        assert_eq!(included.allowance, 10.0);
        assert_eq!(included.remaining_fraction(), Some(0.32));
        assert_eq!(
            included.period.as_ref().unwrap().start_ms,
            1_761_955_200_000
        );
        assert_eq!(decoded.balance.purchased, Some(5.0));
    }

    #[test]
    fn missing_percent_keeps_window_absent() {
        let body = r#"{"included":{"balance_usd":1,"allowance_usd":0,"session":{"remaining_percent":null}}}"#;
        let decoded = decode_balance(body).unwrap();
        assert!(decoded.balance.limit("session").is_none());
        assert_eq!(
            decoded
                .balance
                .included
                .as_ref()
                .unwrap()
                .remaining_fraction(),
            None
        );
    }

    #[test]
    fn empty_balance_is_invalid() {
        assert_eq!(decode_balance("{}").unwrap_err().kind_str(), "invalid");
        assert_eq!(decode_balance("{bad").unwrap_err().kind_str(), "invalid");
    }

    #[test]
    fn decodes_usage_buckets_and_groups() {
        let body = r#"
        {
          "range": "7d",
          "granularity": "day",
          "from": "2025-11-08T00:00:00Z",
          "until": "2025-11-15T00:00:00Z",
          "totals": { "request_count": 4276, "usage_usd": 1.25, "input_tokens": 130000000,
                      "cached_input_tokens": 5000, "output_tokens": 900,
                      "groups": [{"model":"llama3","request_count":10,"usage_usd":0.5}] },
          "buckets": [
            { "from": "2025-11-14T00:00:00Z", "until": "2025-11-15T00:00:00Z", "partial": true,
              "metrics": {"request_count": 5, "usage_usd": 0.25} }
          ]
        }"#;
        let usage = decode_usage(body, "7d").unwrap();
        assert_eq!(usage.range, "7d");
        assert_eq!(usage.granularity, "day");
        assert_eq!(usage.totals.request_count, 4276);
        assert_eq!(usage.totals.usage_usd, Some(1.25));
        assert_eq!(usage.totals.input_tokens, Some(130_000_000));
        assert_eq!(usage.groups.len(), 1);
        assert_eq!(usage.groups[0].model, "llama3");
        assert_eq!(usage.buckets.len(), 1);
        assert!(usage.buckets[0].partial);
        assert_eq!(usage.buckets[0].metrics.request_count, 5);
    }

    #[test]
    fn usage_without_time_range_is_invalid() {
        assert_eq!(decode_usage("{}", "24h").unwrap_err().kind_str(), "invalid");
        assert_eq!(
            decode_usage("{oops", "24h").unwrap_err().kind_str(),
            "invalid"
        );
    }
}
