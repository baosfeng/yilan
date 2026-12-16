//! Gemini（Antigravity）额度解码 —— 纯函数，离线可测。
//!
//! **不走 HTTP**：OpenUsage 的 Antigravity provider 是本地运行 `agy usage --json`（Google 登录后的
//! Antigravity CLI），没有公开 HTTP 额度端点，因此本轮只实现该 CLI JSON 输出的解码，
//! 不伪造端点、不自动拉起 CLI；真实登录/CLI 输出未验证。响应形状取自 OpenUsage
//! `Providers/Antigravity/AntigravityUsageMapper.swift` 与单测夹具。
//!
//! 字段：`command.data.groups[].buckets[] = {id, window: "5h"|"weekly", remaining_fraction, reset_time?, disabled?}`。
//! `remaining_fraction` 是**剩余**比例（0..1），直接使用（不要 1-x）；`reset_time` 为 Unix epoch 表示
//! 「未使用的窗口」→ 无重置时刻。未知 id 忽略；已知 id 的字段不合法 → invalid。

use std::collections::HashSet;

use serde_json::Value;
use yilan_core::billing::{Balance, PercentLimit, QuotaWindow, WindowKind};

use crate::decode::{invalid_json, parse_rfc3339_ms, Decoded};
use crate::error::DecodeError;

struct Metric {
    id: &'static str,
    window: &'static str,
    kind: WindowKind,
    duration_secs: i64,
    title: &'static str,
}

/// OpenUsage 的 5 个指标（顺序即展示顺序）。
const METRICS: [Metric; 5] = [
    Metric {
        id: "gemini-5h",
        window: "5h",
        kind: WindowKind::Session,
        duration_secs: 18_000,
        title: "Gemini 5 小时",
    },
    Metric {
        id: "gemini-weekly",
        window: "weekly",
        kind: WindowKind::Weekly,
        duration_secs: 604_800,
        title: "Gemini 每周",
    },
    Metric {
        id: "gemini-argon-wtu-weekly",
        window: "weekly",
        kind: WindowKind::Weekly,
        duration_secs: 604_800,
        title: "Argon 每周",
    },
    Metric {
        id: "3p-5h",
        window: "5h",
        kind: WindowKind::Session,
        duration_secs: 18_000,
        title: "其它 5 小时",
    },
    Metric {
        id: "3p-weekly",
        window: "weekly",
        kind: WindowKind::Weekly,
        duration_secs: 604_800,
        title: "其它 每周",
    },
];

/// 解析 `agy usage --json` 的输出。
pub fn decode(body: &str) -> Result<Decoded, DecodeError> {
    let root: Value =
        serde_json::from_str(body).map_err(|_| invalid_json("Gemini (Antigravity)"))?;
    let status = root.get("status").and_then(Value::as_str);
    let command = root.get("command").and_then(Value::as_object);
    let name = command
        .and_then(|command| command.get("name"))
        .and_then(Value::as_str);
    if status != Some("SUCCESS") || name != Some("usage") {
        return Err(DecodeError::invalid(
            "Antigravity CLI 输出不是成功的 usage 响应（可能未登录或接口已变更）",
        ));
    }
    let groups = command
        .and_then(|command| command.get("data"))
        .and_then(|data| data.get("groups"))
        .and_then(Value::as_array)
        .ok_or_else(|| DecodeError::invalid("Antigravity CLI 输出缺少 groups"))?;

    // (指标下标, 剩余比例, 重置时刻)
    let mut reported: Vec<(usize, f64, Option<i64>)> = Vec::new();
    let mut seen = HashSet::new();
    for group in groups {
        let buckets = group
            .get("buckets")
            .and_then(Value::as_array)
            .ok_or_else(|| DecodeError::invalid("Antigravity 输出缺少 buckets"))?;
        for bucket in buckets {
            let id = bucket
                .get("id")
                .and_then(Value::as_str)
                .ok_or_else(|| DecodeError::invalid("Antigravity bucket 缺少 id"))?;
            let Some(index) = METRICS.iter().position(|metric| metric.id == id) else {
                continue;
            };
            if let Some(disabled) = bucket.get("disabled") {
                if !disabled.is_null() {
                    let flag = disabled.as_bool().ok_or_else(|| {
                        DecodeError::invalid("Antigravity bucket 的 disabled 不是布尔")
                    })?;
                    if flag {
                        continue;
                    }
                }
            }
            if !seen.insert(id) {
                return Err(DecodeError::invalid("Antigravity 输出了重复的额度指标"));
            }
            let window = bucket
                .get("window")
                .and_then(Value::as_str)
                .ok_or_else(|| DecodeError::invalid("Antigravity bucket 缺少 window"))?;
            if window != METRICS[index].window {
                return Err(DecodeError::invalid(
                    "Antigravity bucket 的 window 与 id 不匹配",
                ));
            }
            let remaining = bucket
                .get("remaining_fraction")
                .and_then(Value::as_f64)
                .filter(|value| value.is_finite())
                .ok_or_else(|| {
                    DecodeError::invalid("Antigravity bucket 缺少 remaining_fraction")
                })?;
            if !(0.0..=1.0).contains(&remaining) {
                return Err(DecodeError::invalid(
                    "Antigravity 的 remaining_fraction 超出 0..1",
                ));
            }
            let reset_ms = match bucket.get("reset_time") {
                None | Some(Value::Null) => None,
                Some(Value::String(text)) => {
                    let ms = parse_rfc3339_ms(text).ok_or_else(|| {
                        DecodeError::invalid("Antigravity 的 reset_time 无法解析")
                    })?;
                    // 未使用的窗口会用 Unix epoch 表示“无重置时刻”。
                    (ms > 0).then_some(ms)
                }
                Some(_) => {
                    return Err(DecodeError::invalid("Antigravity 的 reset_time 不是字符串"))
                }
            };
            reported.push((index, remaining, reset_ms));
        }
    }
    if reported.is_empty() {
        return Err(DecodeError::invalid(
            "Antigravity CLI 输出里没有可识别的额度窗口",
        ));
    }

    let mut limits = Vec::new();
    for (index, metric) in METRICS.iter().enumerate() {
        let Some((_, remaining, reset_ms)) = reported.iter().find(|(at, ..)| *at == index) else {
            continue;
        };
        let window = reset_ms.map(|ms| QuotaWindow::new(metric.kind, metric.duration_secs, ms));
        limits.push(
            PercentLimit::new(metric.id, metric.title, Some(*remaining))
                .with_resets(*reset_ms)
                .with_window(window),
        );
    }
    Ok(Decoded::new(Balance::usd().with_limits(limits)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn response(buckets: &str) -> String {
        format!(
            r#"{{"status":"SUCCESS","command":{{"name":"usage","data":{{"description":"Usage","groups":[{{"name":"g","buckets":[{buckets}]}}]}}}}}}"#
        )
    }

    /// OpenUsage 单测夹具（AntigravityUsageMapperTests）。
    const FIXTURE: &str = r#"{
      "status":"SUCCESS",
      "command":{"name":"usage","data":{"description":"Usage","groups":[
        {"name":"Claude and GPT models","buckets":[
          {"id":"3p-weekly","window":"weekly","remaining_fraction":0.25},
          {"id":"3p-5h","window":"5h","remaining_fraction":0.5,"reset_time":"2026-12-07T01:02:03.123Z"}
        ]},
        {"name":"Gemini Models","buckets":[
          {"id":"gemini-weekly","window":"weekly","remaining_fraction":0},
          {"id":"gemini-5h","window":"5h","remaining_fraction":1,"reset_time":"1970-01-01T00:00:00Z"}
        ]},
        {"name":"Gemini 4 Argon","buckets":[
          {"id":"gemini-argon-wtu-weekly","window":"weekly","remaining_fraction":0.75}
        ]}
      ]}}
    }"#;

    #[test]
    fn decodes_five_buckets_in_dashboard_order_with_remaining_direction() {
        let decoded = decode(FIXTURE).unwrap();
        let ids: Vec<&str> = decoded
            .balance
            .limits
            .iter()
            .map(|l| l.id.as_str())
            .collect();
        assert_eq!(
            ids,
            vec![
                "gemini-5h",
                "gemini-weekly",
                "gemini-argon-wtu-weekly",
                "3p-5h",
                "3p-weekly"
            ]
        );
        let session = decoded.balance.limit("gemini-5h").unwrap();
        // remaining_fraction = 1 → 剩余 100%，不是 0%。
        assert_eq!(session.remaining, Some(1.0));
        assert!(session.window.is_none(), "epoch 重置时间按无重置时刻处理");
        let weekly = decoded.balance.limit("gemini-weekly").unwrap();
        assert_eq!(weekly.remaining, Some(0.0));
        assert_eq!(weekly.window, None);
        let argon = decoded.balance.limit("gemini-argon-wtu-weekly").unwrap();
        assert_eq!(argon.remaining, Some(0.75));
        let other = decoded.balance.limit("3p-5h").unwrap();
        assert_eq!(other.remaining, Some(0.5));
        let reset = other.resets_at_ms.unwrap();
        assert_eq!(reset, 1_796_605_323_123);
        let window = other.window.as_ref().unwrap();
        assert_eq!(window.kind, WindowKind::Session);
        assert_eq!(window.duration_secs, 18_000);
        assert_eq!(window.resets_at_ms, reset);
    }

    #[test]
    fn ignores_unknown_and_disabled_but_validates_enabled_buckets() {
        let valid = r#"{"id":"gemini-5h","window":"5h","remaining_fraction":1,"reset_time":"2028-02-29T03:02:03.123456+02:00"}"#;
        let extra = r#"{"id":"future","window":{},"disabled":"unknown"},{"id":"3p-weekly","disabled":true,"remaining_fraction":"unavailable"}"#;
        let body = response(&format!("{valid},{extra}"));
        let decoded = decode(&body).unwrap();
        assert_eq!(decoded.balance.limits.len(), 1);
        let limit = &decoded.balance.limits[0];
        assert_eq!(limit.remaining, Some(1.0));
        assert_eq!(limit.resets_at_ms, Some(1_835_398_923_123));
        assert_eq!(limit.window.as_ref().unwrap().kind, WindowKind::Session);
    }

    #[test]
    fn rejects_failures_malformed_quotas_and_unknown_only_output() {
        let valid = r#"{"id":"gemini-5h","window":"5h","remaining_fraction":0.5}"#;
        let cases = vec![
            "not JSON".to_string(),
            FIXTURE.replace("SUCCESS", "ERROR"),
            FIXTURE.replace("\"name\":\"usage\"", "\"name\":\"other\""),
            response(""),
            response(r#"{"id":"future","window":"weekly","remaining_fraction":1}"#),
            response(&format!("{valid},{valid}")),
            response(r#"{"id":"3p-5h","window":"weekly","remaining_fraction":1}"#),
            response(r#"{"id":"3p-5h","window":"5h","remaining_fraction":true}"#),
            response(r#"{"id":"3p-5h","window":"5h","remaining_fraction":1.01}"#),
            response(r#"{"id":"3p-5h","window":"5h","remaining_fraction":-0.1}"#),
            response(r#"{"id":"3p-5h","window":"5h","remaining_fraction":0,"reset_time":"bad"}"#),
            response(
                r#"{"id":"3p-5h","window":"5h","remaining_fraction":0,"reset_time":"2026-02-31T10:30:00Z"}"#,
            ),
            response(
                r#"{"id":"3p-5h","window":"5h","remaining_fraction":0,"reset_time":"2026-12-06T24:15:00Z"}"#,
            ),
            response(
                r#"{"id":"3p-5h","window":"5h","remaining_fraction":0.5,"disabled":"unknown"}"#,
            ),
            "{}".to_string(),
        ];
        for body in cases {
            assert_eq!(decode(&body).unwrap_err().kind_str(), "invalid", "{body}");
        }
    }
}
