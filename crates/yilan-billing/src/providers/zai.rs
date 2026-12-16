//! Z.ai（GLM Coding Plan）额度解码（`GET /api/monitor/usage/quota/limit`）—— 纯函数，离线可测。
//!
//! 端点与响应形状来自 OpenUsage `Providers/ZAI/ZAIUsageClient.swift` + `ZAIUsageMapper.swift`；
//! 真实凭据未验证（夹具取自 OpenUsage 单测中的 2026-08 实测响应）。
//! - 认证：`Authorization: Bearer <z.ai API key>`。
//! - `data.limits[]`：`TOKENS_LIMIT`（旧名）或 `CREDIT_LIMIT`（2026-08 新名）是百分比额度，
//!   `percentage` 是**已用**百分比；`unit` 3=小时 / 4=天 / 5=30 天 / 6=周，`number` 为数量。
//! - `TIME_LIMIT` 是网页搜索次数额度：`currentValue` 已用 / `usage` 上限。
//! - `nextResetTime` 是 epoch 毫秒；当前 5 小时窗口实测可能不带重置时刻 → 该行无窗口。
//! - `success == false`：消息含 `coding plan` → forbidden；`code == 401` → unauthorized。

use std::collections::HashSet;

use serde::Deserialize;
use yilan_core::billing::{
    remaining_from_amounts, remaining_from_used_percent, Balance, PercentLimit, QuotaWindow,
    WindowKind,
};

use crate::decode::{epoch_to_ms, invalid_json, Decoded};
use crate::error::{DecodeError, ErrorKind};

const HOUR_MS: f64 = 3_600_000.0;
const DAY_MS: f64 = 86_400_000.0;
const WEEK_MS: f64 = 604_800_000.0;
const MONTH_MS: f64 = 2_592_000_000.0;

#[derive(Debug, Default, Deserialize)]
struct ResponseDto {
    #[serde(default)]
    success: Option<bool>,
    #[serde(default)]
    code: Option<f64>,
    #[serde(default)]
    msg: Option<String>,
    #[serde(default)]
    data: Option<DataDto>,
    #[serde(default)]
    limits: Option<Vec<LimitDto>>,
}

#[derive(Debug, Default, Deserialize)]
struct DataDto {
    #[serde(default)]
    limits: Option<Vec<LimitDto>>,
}

#[derive(Debug, Default, Deserialize)]
struct LimitDto {
    #[serde(default, rename = "type")]
    kind: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    unit: Option<f64>,
    #[serde(default)]
    number: Option<f64>,
    #[serde(default)]
    percentage: Option<f64>,
    #[serde(default, rename = "nextResetTime")]
    next_reset_time: Option<f64>,
    #[serde(default)]
    usage: Option<f64>,
    #[serde(default, rename = "currentValue")]
    current_value: Option<f64>,
}

/// 解析 `GET /api/monitor/usage/quota/limit` 响应。
pub fn decode(body: &str) -> Result<Decoded, DecodeError> {
    let dto: ResponseDto = serde_json::from_str(body).map_err(|_| invalid_json("Z.ai"))?;
    if dto.success == Some(false) {
        let msg = dto.msg.as_deref().unwrap_or_default().to_ascii_lowercase();
        if msg.contains("coding plan") {
            return Err(DecodeError::forbidden("当前账号未开通 GLM Coding Plan"));
        }
        if dto.code == Some(401.0) {
            return Err(DecodeError::new(ErrorKind::Unauthorized, ""));
        }
        return Err(DecodeError::invalid("Z.ai 返回失败（接口可能已变更）"));
    }
    let entries = dto
        .data
        .as_ref()
        .and_then(|data| data.limits.as_ref())
        .or(dto.limits.as_ref())
        .ok_or_else(|| DecodeError::invalid("响应里没有额度窗口（接口可能已变更）"))?;

    let mut limits = Vec::new();
    let mut seen = HashSet::new();
    for entry in entries {
        let kind = entry
            .kind
            .as_deref()
            .or(entry.name.as_deref())
            .unwrap_or("");
        match kind {
            "TOKENS_LIMIT" | "CREDIT_LIMIT" => {
                if let Some(limit) = token_limit(entry, &seen)? {
                    seen.insert(limit.id.clone());
                    limits.push(limit);
                }
            }
            "TIME_LIMIT" => {
                let limit = search_limit(entry, &seen)?;
                seen.insert(limit.id.clone());
                limits.push(limit);
            }
            _ => continue,
        }
    }
    if limits.is_empty() {
        return Err(DecodeError::invalid(
            "响应里没有额度窗口（接口可能已变更或额度类型未知）",
        ));
    }
    Ok(Decoded::new(Balance::usd().with_limits(limits)))
}

fn token_limit(
    entry: &LimitDto,
    seen: &HashSet<String>,
) -> Result<Option<PercentLimit>, DecodeError> {
    let unit = entry
        .unit
        .filter(|value| value.is_finite())
        .ok_or_else(|| DecodeError::invalid("Z.ai 额度缺少 unit"))?;
    let number = entry
        .number
        .filter(|value| value.is_finite() && *value > 0.0)
        .ok_or_else(|| DecodeError::invalid("Z.ai 额度缺少窗口长度"))?;
    let unit_ms = match unit as i64 {
        3 => HOUR_MS,
        4 => DAY_MS,
        6 => WEEK_MS,
        5 => MONTH_MS,
        _ => return Ok(None),
    };
    let duration_ms = unit_ms * number;
    if !duration_ms.is_finite() || duration_ms < 1.0 || duration_ms > i64::MAX as f64 {
        return Err(DecodeError::invalid("Z.ai 额度窗口长度非法"));
    }
    let duration_secs = (duration_ms / 1_000.0).round() as i64;
    let percentage = entry
        .percentage
        .filter(|value| value.is_finite())
        .ok_or_else(|| DecodeError::invalid("Z.ai 额度缺少 percentage"))?;
    let reset_ms = entry.next_reset_time.and_then(epoch_to_ms);
    let window_kind = WindowKind::from_secs(duration_secs);
    let title = QuotaWindow::new(window_kind, duration_secs, reset_ms.unwrap_or(0)).title();
    let window = reset_ms.map(|ms| QuotaWindow::new(window_kind, duration_secs, ms));
    let id = unique_id(&format!("zai-{}", window_kind.as_str()), seen);
    Ok(Some(
        PercentLimit::new(id, title, remaining_from_used_percent(Some(percentage)))
            .with_resets(reset_ms)
            .with_window(window),
    ))
}

fn search_limit(entry: &LimitDto, seen: &HashSet<String>) -> Result<PercentLimit, DecodeError> {
    let used = entry
        .current_value
        .filter(|value| value.is_finite() && *value >= 0.0)
        .ok_or_else(|| DecodeError::invalid("Z.ai 搜索额度缺少 currentValue"))?;
    let cap = entry
        .usage
        .filter(|value| value.is_finite() && *value >= 0.0)
        .ok_or_else(|| DecodeError::invalid("Z.ai 搜索额度缺少 usage"))?;
    let reset_ms = entry.next_reset_time.and_then(epoch_to_ms);
    let remaining = remaining_from_amounts(Some(used), Some(cap));
    let window = reset_ms.map(|ms| QuotaWindow::new(WindowKind::Monthly, 2_592_000, ms));
    Ok(
        PercentLimit::new(unique_id("zai-web-search", seen), "Web 搜索", remaining)
            .with_resets(reset_ms)
            .with_window(window)
            .with_amounts(Some(used), Some(cap), Some("count")),
    )
}

fn unique_id(base: &str, seen: &HashSet<String>) -> String {
    if !seen.contains(base) {
        return base.to_string();
    }
    let mut index = 2u32;
    loop {
        let candidate = format!("{base}-{index}");
        if !seen.contains(&candidate) {
            return candidate;
        }
        index += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// OpenUsage 单测里的实测响应（2026 年，GLM Coding Pro）。
    const LIVE_QUOTA: &str = r#"{
      "code":200,"msg":"Operation successful","success":true,
      "data":{"limits":[
        {"type":"TOKENS_LIMIT","unit":3,"number":5,"percentage":17,"nextResetTime":1782724971179},
        {"type":"TOKENS_LIMIT","unit":6,"number":1,"percentage":3,"nextResetTime":1783305486997},
        {"type":"TIME_LIMIT","unit":5,"number":1,"usage":1000,"currentValue":0,"remaining":1000,"percentage":0,"nextResetTime":1785292686976}
      ],"level":"pro"}
    }"#;

    /// 2026-08-13 GLM Coding Lite：type 改名 CREDIT_LIMIT，5 小时窗口不带 nextResetTime。
    const LIVE_CREDIT_QUOTA: &str = r#"{
      "code":200,"msg":"Operation successful","success":true,
      "data":{"limits":[
        {"type":"CREDIT_LIMIT","unit":3,"number":5,"usage":2000,"currentValue":0,"remaining":2000,"percentage":0},
        {"type":"CREDIT_LIMIT","unit":6,"number":1,"usage":10000,"currentValue":9855,"remaining":145,"percentage":98,"nextResetTime":1786685679998}
      ],"level":"lite"}
    }"#;

    #[test]
    fn maps_live_tokens_payload_to_session_weekly_and_web_search() {
        let decoded = decode(LIVE_QUOTA).unwrap();
        assert_eq!(decoded.balance.limits.len(), 3);
        let session = decoded.balance.limit("zai-session").unwrap();
        assert_eq!(session.title, "5 小时");
        assert_eq!(session.remaining, Some(0.83));
        assert_eq!(session.resets_at_ms, Some(1_782_724_971_179));
        let window = session.window.as_ref().unwrap();
        assert_eq!(window.kind, WindowKind::Session);
        assert_eq!(window.duration_secs, 18_000);

        let weekly = decoded.balance.limit("zai-weekly").unwrap();
        assert_eq!(weekly.title, "每周");
        assert_eq!(weekly.remaining, Some(0.97));
        assert_eq!(weekly.window.as_ref().unwrap().duration_secs, 604_800);

        let web = decoded.balance.limit("zai-web-search").unwrap();
        assert_eq!(web.title, "Web 搜索");
        assert_eq!(web.remaining, Some(1.0));
        assert_eq!(web.used, Some(0.0));
        assert_eq!(web.limit, Some(1000.0));
        assert_eq!(web.unit.as_deref(), Some("count"));
        assert_eq!(web.window.as_ref().unwrap().kind, WindowKind::Monthly);
    }

    #[test]
    fn maps_credit_limit_payload_and_missing_reset_means_no_window() {
        let decoded = decode(LIVE_CREDIT_QUOTA).unwrap();
        assert_eq!(decoded.balance.limits.len(), 2);
        let session = decoded.balance.limit("zai-session").unwrap();
        assert_eq!(session.remaining, Some(1.0));
        assert!(session.window.is_none());
        assert_eq!(session.resets_at_ms, None);
        let weekly = decoded.balance.limit("zai-weekly").unwrap();
        assert!((weekly.remaining.unwrap() - 0.02).abs() < 1e-9);
        assert_eq!(weekly.resets_at_ms, Some(1_786_685_679_998));
    }

    #[test]
    fn body_level_errors_map_to_forbidden_unauthorized_invalid() {
        let no_plan = r#"{"code":500,"msg":"当前用户不存在coding plan","success":false}"#;
        assert_eq!(decode(no_plan).unwrap_err().kind_str(), "forbidden");
        assert!(decode(no_plan)
            .unwrap_err()
            .message()
            .contains("GLM Coding Plan"));
        let refused = r#"{"code":401,"msg":"token expired or incorrect","success":false}"#;
        assert_eq!(decode(refused).unwrap_err().kind_str(), "unauthorized");
        let other = r#"{"code":500,"msg":"internal error","success":false}"#;
        assert_eq!(decode(other).unwrap_err().kind_str(), "invalid");
    }

    #[test]
    fn malformed_limits_never_become_zero_usage() {
        for body in [
            r#"{"data":{"limits":[{"type":"TOKENS_LIMIT","unit":3,"number":5}]}}"#,
            r#"{"data":{"limits":[{"type":"TOKENS_LIMIT","unit":3,"number":5,"percentage":true}]}}"#,
            r#"{"data":{"limits":[{"type":"TIME_LIMIT","usage":1000}]}}"#,
            r#"{"data":{"limits":[{"type":"TIME_LIMIT","currentValue":10}]}}"#,
            r#"{"data":{"limits":[{"type":"TIME_LIMIT","currentValue":-1,"usage":1000}]}}"#,
            r#"{"data":[]}"#,
            r#"{"data":{}}"#,
            r#"{"data":{"limits":{}}}"#,
            r#"{"data":{"limits":[]}}"#,
            "{}",
            "not-json",
        ] {
            assert_eq!(decode(body).unwrap_err().kind_str(), "invalid", "{body}");
        }
    }

    #[test]
    fn unknown_limits_are_skipped_without_hiding_known_meters() {
        let unknown = r#"{"data":{"limits":[{"type":"FUTURE_LIMIT"},{"type":"TOKENS_LIMIT","unit":99,"number":1,"percentage":70}]}}"#;
        assert_eq!(decode(unknown).unwrap_err().kind_str(), "invalid");
        let mixed = r#"{"data":{"limits":[{"type":"FUTURE_LIMIT"},{"type":"TOKENS_LIMIT","unit":3,"number":5,"percentage":25}]}}"#;
        let decoded = decode(mixed).unwrap();
        assert_eq!(decoded.balance.limits.len(), 1);
        assert_eq!(decoded.balance.limits[0].remaining, Some(0.75));
    }
}
