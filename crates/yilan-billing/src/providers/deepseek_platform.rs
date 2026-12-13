//! DeepSeek 平台用量解码（浏览器会话）。
//!
//! 两个端点（同一账号、同一窗口）：
//! - `GET /api/v0/usage/by_api_key/amount?start=&end=&tz=28800`：token 用量（按 key × model × 天桶）
//! - `GET /api/v0/usage/by_api_key/cost?start=&end=&tz=28800`：花费金额（按币种分组，金额是字符串）
//!
//! 实测口径：`bucket` 是 86400（天桶）；`end` 必须是「今天 00:00 CST」，今天的数据查不到；
//! 跨度 7 天可用（更大 `biz_code=1 INVALID_PARAM`）。`usage` 是开放 map，按四个已知键取数，
//! 未知键一律累加到 `UsageMetrics.other`（不 panic、不丢值）。

use std::collections::BTreeMap;

use serde::de::DeserializeOwned;
use serde::Deserialize;
use yilan_core::billing::{Balance, PercentLimit};

use crate::decode::{
    amount_value, invalid_json, Decoded, Usage, UsageBucket, UsageGroup, UsageMetrics,
};
use crate::error::DecodeError;

/// 平台站点时区偏移（秒）：CST = UTC+8，无夏令时。
pub const TZ_OFFSET_SECS: i64 = 28_800;
/// 一天（秒）。
pub const DAY_SECS: i64 = 86_400;
/// 查询跨度：7 天（实测 200；更大会 INVALID_PARAM）。
pub const SPAN_SECS: i64 = 7 * DAY_SECS;
/// 平台用量的最小刷新间隔（WAF 敏感，≥300s）。
pub const MIN_REFRESH_SECS: i64 = 300;
/// 用量窗口 id（提醒状态键的一半，改了会让告警重发）。
pub const USAGE_WINDOW_ID: &str = "platform-usage";
/// 用量窗口标题：已结算的历史，不含今天。
pub const USAGE_WINDOW_TITLE: &str = "近 7 天（不含今日）";
/// `Usage.range` 口径。
pub const USAGE_RANGE: &str = "7d";

/// 实测的四个 usage 键（其余归 `other`）。
pub const KEY_UNCACHED_IN: &str = "PROMPT_CACHE_MISS_TOKEN";
pub const KEY_CACHE_READ: &str = "PROMPT_CACHE_HIT_TOKEN";
pub const KEY_OUTPUT: &str = "RESPONSE_TOKEN";
pub const KEY_REQUESTS: &str = "REQUEST";

/// 查询窗口（epoch 秒）：`[前 7 天 00:00 CST, 今天 00:00 CST)`。
///
/// 今天的数据还没结算，`end` 必须是今天 00:00；否则平台报 `query.end` 参数错。
pub fn window_bounds(now_ms: i64) -> (i64, i64) {
    let now_secs = now_ms.div_euclid(1_000);
    let today_start = (now_secs + TZ_OFFSET_SECS).div_euclid(DAY_SECS) * DAY_SECS - TZ_OFFSET_SECS;
    (today_start - SPAN_SECS, today_start)
}

/// 花费汇总（按币种取一组：CNY 优先，否则第一组）。
#[derive(Clone, Debug, PartialEq)]
pub struct CostSummary {
    pub currency: String,
    pub total: f64,
}

/// 校验外两层信封（`code` / `biz_code` 都要 0），再解 `biz_data`。
fn parse_envelope<T: DeserializeOwned>(body: &str, provider: &str) -> Result<T, DecodeError> {
    let value: serde_json::Value =
        serde_json::from_str(body).map_err(|_| invalid_json(provider))?;
    let code = value
        .get("code")
        .and_then(serde_json::Value::as_i64)
        .unwrap_or(0);
    if code != 0 {
        let message = value.get("msg").and_then(serde_json::Value::as_str);
        return Err(DecodeError::invalid(format!(
            "DeepSeek 平台返回 code={code}{}",
            suffix(message)
        )));
    }
    let data = value
        .get("data")
        .ok_or_else(|| DecodeError::invalid("DeepSeek 平台响应缺少 data"))?;
    let biz_code = data
        .get("biz_code")
        .and_then(serde_json::Value::as_i64)
        .unwrap_or(0);
    if biz_code != 0 {
        let message = data.get("biz_msg").and_then(serde_json::Value::as_str);
        return Err(DecodeError::invalid(format!(
            "DeepSeek 平台返回 biz_code={biz_code}{}",
            suffix(message)
        )));
    }
    let biz_data = data
        .get("biz_data")
        .ok_or_else(|| DecodeError::invalid("DeepSeek 平台响应缺少 biz_data"))?;
    serde_json::from_value(biz_data.clone())
        .map_err(|_| DecodeError::invalid("DeepSeek 平台 biz_data 形态不符"))
}

fn suffix(message: Option<&str>) -> String {
    match message.map(str::trim).filter(|message| !message.is_empty()) {
        Some(message) => format!("（{message}）"),
        None => String::new(),
    }
}

#[derive(Debug, Default, Deserialize)]
struct ApiKeyDto {
    #[serde(default)]
    name: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct AmountSeries {
    #[serde(default)]
    api_key: Option<ApiKeyDto>,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    buckets: Vec<AmountBucket>,
}

#[derive(Debug, Default, Deserialize)]
struct AmountBucket {
    #[serde(default)]
    time: Option<i64>,
    #[serde(default)]
    usage: Option<serde_json::Map<String, serde_json::Value>>,
}

#[derive(Debug, Default, Deserialize)]
struct AmountData {
    #[serde(default)]
    start: Option<i64>,
    #[serde(default)]
    end: Option<i64>,
    #[serde(default)]
    bucket: Option<i64>,
    #[serde(default)]
    #[allow(dead_code)]
    models: Vec<String>,
    #[serde(default)]
    series: Vec<AmountSeries>,
    #[serde(default)]
    #[allow(dead_code)]
    functions: Vec<String>,
    #[serde(default)]
    function_series: Vec<AmountSeries>,
}

#[derive(Debug, Default, Deserialize)]
struct CostBucket {
    #[serde(default)]
    cost: Option<serde_json::Value>,
}

#[derive(Debug, Default, Deserialize)]
struct CostSeries {
    #[serde(default)]
    buckets: Vec<CostBucket>,
}

#[derive(Debug, Default, Deserialize)]
struct CostGroup {
    #[serde(default)]
    currency: Option<String>,
    #[serde(default)]
    series: Vec<CostSeries>,
}

#[derive(Debug, Default, Deserialize)]
struct CostData {
    #[serde(default)]
    data: Vec<CostGroup>,
}

/// 解析 amount 响应 → 统一用量结构（含按 model × key 的分组与天桶）。
pub fn decode_amount(body: &str) -> Result<Usage, DecodeError> {
    let data: AmountData = parse_envelope(body, "DeepSeek 用量")?;
    let bucket_secs = data.bucket.filter(|secs| *secs > 0).unwrap_or(DAY_SECS);
    let mut totals = UsageMetrics::default();
    let mut group_totals: BTreeMap<String, UsageMetrics> = BTreeMap::new();
    let mut bucket_totals: BTreeMap<i64, UsageMetrics> = BTreeMap::new();
    let mut bucket_groups: BTreeMap<(i64, String), UsageMetrics> = BTreeMap::new();
    let mut first_ms: Option<i64> = None;
    let mut last_ms: Option<i64> = None;

    for series in data.series.iter().chain(data.function_series.iter()) {
        let label = group_label(series);
        for bucket in &series.buckets {
            // 没有 time 的分桶无法落时间轴，跳过（不 panic、不造 0）。
            let Some(time) = bucket.time.filter(|time| *time > 0) else {
                continue;
            };
            let from_ms = time.saturating_mul(1_000);
            let metrics = metrics_of(bucket.usage.as_ref());
            merge(&mut totals, &metrics);
            merge(group_totals.entry(label.clone()).or_default(), &metrics);
            merge(bucket_totals.entry(from_ms).or_default(), &metrics);
            merge(
                bucket_groups.entry((from_ms, label.clone())).or_default(),
                &metrics,
            );
            first_ms = Some(first_ms.map_or(from_ms, |current| current.min(from_ms)));
            last_ms = Some(last_ms.map_or(from_ms, |current| current.max(from_ms)));
        }
    }

    let from_ms = data
        .start
        .map(|secs| secs.saturating_mul(1_000))
        .or(first_ms)
        .unwrap_or(0);
    let until_ms = data
        .end
        .map(|secs| secs.saturating_mul(1_000))
        .or_else(|| last_ms.map(|last| last.saturating_add(bucket_secs * 1_000)))
        .unwrap_or(from_ms);

    let groups: Vec<UsageGroup> = group_totals
        .into_iter()
        .map(|(model, metrics)| group_of(model, &metrics))
        .collect();
    let mut buckets = Vec::with_capacity(bucket_totals.len());
    for (from_ms, metrics) in bucket_totals {
        let bucket_groups: Vec<UsageGroup> = bucket_groups
            .iter()
            .filter(|((time, _), _)| *time == from_ms)
            .map(|((_, label), metrics)| group_of(label.clone(), metrics))
            .collect();
        buckets.push(UsageBucket {
            from_ms,
            until_ms: from_ms.saturating_add(bucket_secs * 1_000),
            partial: false,
            metrics,
            groups: bucket_groups,
        });
    }

    Ok(Usage {
        range: USAGE_RANGE.to_string(),
        granularity: "day".to_string(),
        from_ms,
        until_ms,
        totals,
        groups,
        buckets,
    })
}

/// 解析 cost 响应 → 花费汇总；没有币种数据就是明确错误（不返回假 0）。
pub fn decode_cost(body: &str) -> Result<CostSummary, DecodeError> {
    let data: CostData = parse_envelope(body, "DeepSeek 花费")?;
    let group = data
        .data
        .iter()
        .find(|group| currency_is(group.currency.as_deref(), "CNY"))
        .or_else(|| data.data.first())
        .ok_or_else(|| DecodeError::invalid("DeepSeek 花费响应里没有币种数据"))?;
    let currency = group
        .currency
        .as_deref()
        .map(str::trim)
        .filter(|currency| !currency.is_empty())
        .unwrap_or("CNY")
        .to_ascii_uppercase();
    let total = group
        .series
        .iter()
        .flat_map(|series| series.buckets.iter())
        // 金额是字符串（可能是 "0"）；缺失 / 非法直接跳过。
        .filter_map(|bucket| amount_value(bucket.cost.as_ref()))
        .sum();
    Ok(CostSummary { currency, total })
}

/// amount + cost 合成一家 provider 的一次结果。
///
/// - `Decoded.balance.purchased` = 花费金额（按币种），币种缺失按国内站 CNY；
/// - `Decoded.balance.limits` 只有一条用量窗口：`remaining = None`（用量不是额度，绝不编成百分比）；
/// - `Decoded.usage` = 四桶 + 按 model × key 的分组 + 天桶。
///
/// cost 请求失败不影响 token 用量（契约第 9 条：失败保留可用数据）。
pub fn decode(amount_body: &str, cost_body: Option<&str>) -> Result<Decoded, DecodeError> {
    let usage = decode_amount(amount_body)?;
    let cost = cost_body.and_then(|body| decode_cost(body).ok());
    let calls = usage.totals.request_count;
    let currency = cost
        .as_ref()
        .map(|cost| cost.currency.clone())
        .unwrap_or_else(|| "CNY".to_string());
    let balance = Balance::new(currency)
        .with_purchased(cost.map(|cost| cost.total))
        .with_limits(vec![PercentLimit::new(
            USAGE_WINDOW_ID,
            USAGE_WINDOW_TITLE,
            None,
        )
        .with_badge(format!("{calls} 次"))]);
    Ok(Decoded::new(balance).with_usage(Some(usage)))
}

fn currency_is(raw: Option<&str>, expected: &str) -> bool {
    raw.map(str::trim)
        .is_some_and(|value| value.eq_ignore_ascii_case(expected))
}

/// 分组标签：`model`，能拿到 key 名时追加 `· key`（同一 model 多把 key 各自成组）。
fn group_label(series: &AmountSeries) -> String {
    let model = series
        .model
        .as_deref()
        .map(str::trim)
        .filter(|model| !model.is_empty())
        .unwrap_or("—");
    let key = series
        .api_key
        .as_ref()
        .and_then(|key| key.name.as_deref())
        .map(str::trim)
        .filter(|name| !name.is_empty());
    match key {
        Some(key) => format!("{model} · {key}"),
        None => model.to_string(),
    }
}

fn group_of(model: String, metrics: &UsageMetrics) -> UsageGroup {
    UsageGroup {
        model,
        request_count: metrics.request_count,
        usage_usd: metrics.usage_usd,
        input_tokens: metrics.input_tokens,
        cached_input_tokens: metrics.cached_input_tokens,
        output_tokens: metrics.output_tokens,
    }
}

/// 一个桶的 `usage` map → 四桶；未知键累加到 `other`（防 panic、不丢值）。
fn metrics_of(usage: Option<&serde_json::Map<String, serde_json::Value>>) -> UsageMetrics {
    let mut metrics = UsageMetrics::default();
    let Some(usage) = usage else {
        return metrics;
    };
    for (key, value) in usage {
        let Some(amount) = amount_value(Some(value)) else {
            continue;
        };
        match key.as_str() {
            KEY_UNCACHED_IN => metrics.input_tokens = Some(tokens(metrics.input_tokens, amount)),
            KEY_CACHE_READ => {
                metrics.cached_input_tokens = Some(tokens(metrics.cached_input_tokens, amount))
            }
            KEY_OUTPUT => metrics.output_tokens = Some(tokens(metrics.output_tokens, amount)),
            KEY_REQUESTS => {
                metrics.request_count = metrics.request_count.saturating_add(count(amount))
            }
            _ => metrics.other += amount,
        }
    }
    metrics
}

fn tokens(current: Option<u64>, amount: f64) -> u64 {
    current.unwrap_or(0).saturating_add(count(amount))
}

fn count(amount: f64) -> u64 {
    if !amount.is_finite() || amount <= 0.0 {
        0
    } else {
        amount.round() as u64
    }
}

fn merge(target: &mut UsageMetrics, source: &UsageMetrics) {
    target.request_count = target.request_count.saturating_add(source.request_count);
    target.input_tokens = add(target.input_tokens, source.input_tokens);
    target.cached_input_tokens = add(target.cached_input_tokens, source.cached_input_tokens);
    target.output_tokens = add(target.output_tokens, source.output_tokens);
    target.usage_usd = target.usage_usd.or(source.usage_usd);
    target.other += source.other;
}

fn add(current: Option<u64>, extra: Option<u64>) -> Option<u64> {
    match (current, extra) {
        (None, None) => None,
        (current, extra) => Some(current.unwrap_or(0).saturating_add(extra.unwrap_or(0))),
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    /// 与真实基线同形（key 名与数字为真实值；不含任何凭据）。
    const AMOUNT: &str = r#"{"code":0,"msg":"","data":{"biz_code":0,"biz_msg":"","biz_data":{"start":1796572800,"end":1797177600,"bucket":86400,"models":["deepseek-flash"],"series":[{"api_key":{"name":"company"},"model":"deepseek-flash","buckets":[{"time":1796745600,"usage":{"RESPONSE_TOKEN":11966,"REQUEST":28,"PROMPT_CACHE_HIT_TOKEN":534912,"PROMPT_CACHE_MISS_TOKEN":24172}}]},{"api_key":{"name":"home"},"model":"deepseek-flash","buckets":[{"time":1796745600,"usage":{"RESPONSE_TOKEN":42,"REQUEST":2,"PROMPT_CACHE_HIT_TOKEN":0,"PROMPT_CACHE_MISS_TOKEN":23989}}]}]}}}"#;

    const COST: &str = r#"{"code":0,"data":{"biz_code":0,"biz_data":{"start":1796572800,"end":1797177600,"bucket":86400,"models":["deepseek-flash"],"data":[{"currency":"CNY","series":[{"model":"deepseek-flash","buckets":[{"time":1796745600,"cost":"0.1896254800000000"}]}]}]}}}"#;

    #[test]
    fn window_bounds_are_cst_midnights() {
        // 2026-12-14T22:00+08:00 → 昨天/今天都按 CST 00:00 切
        let now_ms = 1_797_177_600_000 + 22 * 3_600_000;
        assert_eq!(window_bounds(now_ms), (1_796_572_800, 1_797_177_600));
        assert_eq!(
            window_bounds(1_797_177_600_000),
            (1_796_572_800, 1_797_177_600)
        );
        // 差 1 秒就落到前一个 CST 日
        assert_eq!(
            window_bounds(1_797_177_600_000 - 1),
            (1_796_486_400, 1_797_091_200)
        );
    }

    #[test]
    fn four_buckets_match_real_baseline() {
        let usage = decode_amount(AMOUNT).unwrap();
        assert_eq!(usage.totals.request_count, 30);
        assert_eq!(usage.totals.input_tokens, Some(48_161));
        assert_eq!(usage.totals.cached_input_tokens, Some(534_912));
        assert_eq!(usage.totals.output_tokens, Some(12_008));
        assert_eq!(usage.totals.other, 0.0);
        // 缓存命中率 534912 / (534912 + 48161) = 91.74%
        let read = usage.totals.cached_input_tokens.unwrap() as f64;
        let uncached = usage.totals.input_tokens.unwrap() as f64;
        let rate = (read / (read + uncached) * 100.0 * 100.0).round() / 100.0;
        assert_eq!(rate, 91.74);
        assert_eq!(usage.from_ms, 1_796_572_800_000);
        assert_eq!(usage.until_ms, 1_797_177_600_000);
        assert_eq!(usage.range, USAGE_RANGE);
        assert_eq!(usage.granularity, "day");
    }

    #[test]
    fn per_key_groups_are_preserved() {
        let usage = decode_amount(AMOUNT).unwrap();
        assert_eq!(usage.groups.len(), 2);
        let company = usage
            .groups
            .iter()
            .find(|group| group.model == "deepseek-flash · company")
            .expect("company 分组");
        assert_eq!(company.request_count, 28);
        assert_eq!(company.input_tokens, Some(24_172));
        assert_eq!(company.cached_input_tokens, Some(534_912));
        assert_eq!(company.output_tokens, Some(11_966));
        let home = usage
            .groups
            .iter()
            .find(|group| group.model == "deepseek-flash · home")
            .expect("home 分组");
        assert_eq!(home.request_count, 2);
        assert_eq!(home.input_tokens, Some(23_989));
        assert_eq!(home.cached_input_tokens, Some(0));
        assert_eq!(home.output_tokens, Some(42));
    }

    #[test]
    fn daily_buckets_are_kept() {
        let usage = decode_amount(AMOUNT).unwrap();
        assert_eq!(usage.buckets.len(), 1);
        let bucket = &usage.buckets[0];
        assert_eq!(bucket.from_ms, 1_796_745_600_000);
        assert_eq!(bucket.until_ms, 1_796_745_600_000 + 86_400_000);
        assert_eq!(bucket.metrics.request_count, 30);
        assert_eq!(bucket.groups.len(), 2);
    }

    #[test]
    fn unknown_usage_key_goes_to_other() {
        let body = AMOUNT.replace(
            r#""PROMPT_CACHE_MISS_TOKEN":23989"#,
            r#""PROMPT_CACHE_MISS_TOKEN":23989,"WEIRD_METRIC":7.5"#,
        );
        let usage = decode_amount(&body).unwrap();
        assert_eq!(usage.totals.other, 7.5);
        assert_eq!(usage.totals.input_tokens, Some(48_161));
        assert_eq!(usage.totals.request_count, 30);
    }

    #[test]
    fn empty_models_and_series_do_not_panic() {
        let body = r#"{"code":0,"data":{"biz_code":0,"biz_data":{"start":1,"end":2,"bucket":86400,"models":[],"series":[],"functions":[],"function_series":[]}}}"#;
        let usage = decode_amount(body).unwrap();
        assert_eq!(usage.totals.request_count, 0);
        assert!(usage.groups.is_empty());
        assert!(usage.buckets.is_empty());
        let decoded = decode(body, None).unwrap();
        let window = decoded.balance.limit(USAGE_WINDOW_ID).unwrap();
        assert_eq!(window.remaining, None, "用量不是额度，绝不编成百分比");
        assert_eq!(window.badge.as_deref(), Some("0 次"));
    }

    #[test]
    fn balance_window_is_usage_not_quota() {
        let decoded = decode(AMOUNT, Some(COST)).unwrap();
        assert_eq!(decoded.balance.currency, "CNY");
        assert_eq!(decoded.balance.purchased, Some(0.18962548));
        let window = decoded.balance.limit(USAGE_WINDOW_ID).unwrap();
        assert_eq!(window.title, USAGE_WINDOW_TITLE);
        assert_eq!(window.remaining, None);
        assert_eq!(window.used, None);
        assert_eq!(window.limit, None);
        assert!(window.window.is_none());
        assert_eq!(window.badge.as_deref(), Some("30 次"));
        assert_eq!(decoded.usage.unwrap().totals.request_count, 30);
    }

    #[test]
    fn biz_code_non_zero_is_invalid() {
        let body = r#"{"code":0,"data":{"biz_code":1,"biz_msg":"INVALID_PARAM","biz_data":{}}}"#;
        let error = decode_amount(body).unwrap_err();
        assert_eq!(error.kind_str(), "invalid");
        assert!(
            error.message().contains("INVALID_PARAM"),
            "{}",
            error.message()
        );
    }

    #[test]
    fn outer_code_and_missing_biz_data_are_invalid() {
        let error = decode_amount(r#"{"code":401,"msg":"unauthorized"}"#).unwrap_err();
        assert_eq!(error.kind_str(), "invalid");
        assert!(error.message().contains("401"));
        let error = decode_amount(r#"{"code":0,"data":{"biz_code":0}}"#).unwrap_err();
        assert_eq!(error.kind_str(), "invalid");
        assert_eq!(decode_amount("not json").unwrap_err().kind_str(), "invalid");
    }

    #[test]
    fn cost_is_string_amount_and_currency_grouped() {
        let cost = decode_cost(COST).unwrap();
        assert_eq!(cost.currency, "CNY");
        assert!((cost.total - 0.18962548).abs() < 1e-12);

        let zero = COST.replace("0.1896254800000000", "0");
        assert_eq!(decode_cost(&zero).unwrap().total, 0.0);

        // 多币种：CNY 优先，不求和（不同币种不可加）
        let body = r#"{"code":0,"data":{"biz_code":0,"biz_data":{"data":[{"currency":"USD","series":[{"model":"m","buckets":[{"time":1,"cost":"1.5"}]}]},{"currency":"CNY","series":[{"model":"m","buckets":[{"time":1,"cost":"2.5"}]}]}]}}}"#;
        let cost = decode_cost(body).unwrap();
        assert_eq!(cost.currency, "CNY");
        assert_eq!(cost.total, 2.5);

        // 非法金额跳过，不 panic
        let bad = COST.replace("0.1896254800000000", "oops");
        assert_eq!(decode_cost(&bad).unwrap().total, 0.0);
    }

    #[test]
    fn cost_failure_keeps_usage_and_leaves_purchase_unknown() {
        let decoded = decode(AMOUNT, Some("not json")).unwrap();
        assert_eq!(decoded.balance.purchased, None);
        assert_eq!(decoded.balance.currency, "CNY");
        assert_eq!(decoded.usage.unwrap().totals.request_count, 30);
    }

    #[test]
    fn function_series_are_grouped_too() {
        let body = r#"{"code":0,"data":{"biz_code":0,"biz_data":{"start":1,"end":2,"bucket":86400,"series":[],"function_series":[{"api_key":{"name":"company"},"model":"tool-fetch","buckets":[{"time":1,"usage":{"FUNCTION_CALL":5}}]}]}}}"#;
        let usage = decode_amount(body).unwrap();
        assert_eq!(usage.groups.len(), 1);
        assert_eq!(usage.groups[0].model, "tool-fetch · company");
        // FUNCTION_CALL 不在四个已知键里 → other，绝不静默算成请求数
        assert_eq!(usage.groups[0].request_count, 0);
        assert_eq!(usage.totals.other, 5.0);
    }
}
