//! GitHub Copilot 额度解码（`GET /copilot_internal/user`）—— 纯函数，离线可测。
//!
//! 凭据：GitHub OAuth / PAT，`Authorization: token <token>`（**非公开端点**，见 OpenUsage
//! `Providers/Copilot/CopilotUsageClient.swift`）。响应字段：
//! - `quota_snapshots.{premium_interactions,chat,completions}`：`percent_remaining` 是**剩余**百分比；
//!   缺它时用 `remaining / entitlement`。`unlimited == true` 或 `-1` 哨兵视为无限制、不产出行。
//! - `quota_reset_date` / `limited_user_reset_date`：`YYYY-MM-DD` 或 RFC3339 → 月窗口（30 天）。
//! - 快照都没有时回退 `limited_user_quotas / monthly_quotas`；再没有且 `token_based_billing` 时
//!   用 `premium_interactions.credits_used` 给一条无比例的 Credits 用量行。
//! - 真实凭据未验证；夹具取自 OpenUsage 单测与公开响应形状。

use std::collections::HashMap;

use serde::Deserialize;
use serde_json::Value;
use yilan_core::billing::{remaining_from_amounts, Balance, PercentLimit, QuotaWindow, WindowKind};

use crate::decode::{invalid_json, parse_reset_date_ms, Decoded};
use crate::error::{DecodeError, ErrorKind};

/// OpenUsage 月窗口口径（30 天）。
const MONTH_SECS: i64 = 30 * 86_400;

/// (snapshot key, 限额 id, 展示名)。
const PLAN_WINDOWS: [(&str, &str, &str); 3] = [
    ("premium_interactions", "copilot-premium", "Credits"),
    ("chat", "copilot-chat", "Chat"),
    ("completions", "copilot-completions", "Completions"),
];

#[derive(Debug, Default, Deserialize)]
struct SnapshotDto {
    #[serde(default)]
    entitlement: Option<f64>,
    #[serde(default)]
    remaining: Option<f64>,
    #[serde(default)]
    percent_remaining: Option<f64>,
    #[serde(default)]
    unlimited: Option<bool>,
    #[serde(default)]
    credits_used: Option<f64>,
}

#[derive(Debug, Default, Deserialize)]
struct ResponseDto {
    #[serde(default)]
    copilot_plan: Option<String>,
    #[serde(default)]
    quota_reset_date: Option<Value>,
    #[serde(default)]
    limited_user_reset_date: Option<Value>,
    #[serde(default)]
    quota_snapshots: Option<HashMap<String, SnapshotDto>>,
    #[serde(default)]
    limited_user_quotas: Option<HashMap<String, f64>>,
    #[serde(default)]
    monthly_quotas: Option<HashMap<String, f64>>,
    #[serde(default)]
    token_based_billing: Option<bool>,
}

/// 解析 `GET /copilot_internal/user` 响应。
pub fn decode(body: &str) -> Result<Decoded, DecodeError> {
    let dto: ResponseDto = serde_json::from_str(body).map_err(|_| invalid_json("Copilot"))?;
    let reset_ms = dto
        .quota_reset_date
        .as_ref()
        .and_then(date_value)
        .or_else(|| dto.limited_user_reset_date.as_ref().and_then(date_value));
    let mut limits = Vec::new();

    if let Some(snapshots) = dto.quota_snapshots.as_ref() {
        for (key, id, title) in PLAN_WINDOWS {
            let Some(snapshot) = snapshots.get(key) else {
                continue;
            };
            if let Some(limit) = snapshot_limit(snapshot, id, title, reset_ms) {
                limits.push(limit);
            }
        }
    }

    if limits.is_empty() {
        if let (Some(limited), Some(monthly)) = (
            dto.limited_user_quotas.as_ref(),
            dto.monthly_quotas.as_ref(),
        ) {
            for (key, id, title) in [
                ("chat", "copilot-chat", "Chat"),
                ("completions", "copilot-completions", "Completions"),
            ] {
                if let Some(limit) = legacy_limit(limited, monthly, key, id, title, reset_ms) {
                    limits.push(limit);
                }
            }
        }
    }

    if limits.is_empty() && dto.token_based_billing == Some(true) {
        let credits = dto
            .quota_snapshots
            .as_ref()
            .and_then(|snapshots| snapshots.get("premium_interactions"))
            .and_then(|snapshot| snapshot.credits_used)
            .filter(|value| value.is_finite() && *value > 0.0);
        if let Some(credits) = credits {
            limits.push(
                PercentLimit::new("copilot-credits", "Credits", None).with_amounts(
                    Some(credits),
                    None,
                    Some("credits"),
                ),
            );
        }
    }

    if limits.is_empty() {
        // 空对象 / 完全陌生的 JSON → 接口形态不符（invalid）；有 Copilot 字段但没有可展示
        // 额度（全无限制 / 未订阅 / 无权限）→ unavailable。
        let known_shape = dto.quota_snapshots.is_some()
            || dto.copilot_plan.is_some()
            || dto.limited_user_quotas.is_some()
            || dto.token_based_billing.is_some();
        if known_shape {
            return Err(DecodeError::new(
                ErrorKind::Unavailable,
                "该账号没有可展示的 Copilot 额度（需要 Copilot 订阅或相应权限）",
            ));
        }
        return Err(DecodeError::invalid("响应里没有额度数据（接口可能已变更）"));
    }
    Ok(Decoded::new(Balance::usd().with_limits(limits)))
}

fn date_value(value: &Value) -> Option<i64> {
    value.as_str().and_then(parse_reset_date_ms)
}

fn monthly_window(reset_ms: Option<i64>) -> Option<QuotaWindow> {
    reset_ms.map(|ms| QuotaWindow::new(WindowKind::Monthly, MONTH_SECS, ms))
}

fn snapshot_limit(
    snapshot: &SnapshotDto,
    id: &str,
    title: &str,
    reset_ms: Option<i64>,
) -> Option<PercentLimit> {
    // 无限制：显式标志或 GitHub 的 -1 哨兵；OpenUsage 直接不显示该行。
    if snapshot.unlimited == Some(true)
        || snapshot.entitlement == Some(-1.0)
        || snapshot.remaining == Some(-1.0)
    {
        return None;
    }
    if snapshot.entitlement == Some(0.0) {
        return None;
    }
    let remaining = if let Some(percent_remaining) = snapshot.percent_remaining {
        // percent_remaining 是剩余百分比 → 直接 /100，不做 1 - x。
        (percent_remaining / 100.0).clamp(0.0, 1.0)
    } else {
        let total = snapshot.entitlement?;
        let left = snapshot.remaining?;
        if total <= 0.0 {
            return None;
        }
        (left / total).clamp(0.0, 1.0)
    };
    if !remaining.is_finite() {
        return None;
    }
    let amounts = match (snapshot.entitlement, snapshot.remaining) {
        (Some(total), Some(left)) if total > 0.0 && total.is_finite() && left.is_finite() => {
            Some(((total - left).max(0.0), total))
        }
        (Some(total), None) if total > 0.0 && total.is_finite() => {
            Some((total * (1.0 - remaining), total))
        }
        _ => None,
    };
    let mut limit = PercentLimit::new(id, title, Some(remaining))
        .with_resets(reset_ms)
        .with_window(monthly_window(reset_ms));
    if let Some((used, total)) = amounts {
        limit = limit.with_amounts(Some(used), Some(total), Some("credits"));
    }
    Some(limit)
}

fn legacy_limit(
    limited: &HashMap<String, f64>,
    monthly: &HashMap<String, f64>,
    key: &str,
    id: &str,
    title: &str,
    reset_ms: Option<i64>,
) -> Option<PercentLimit> {
    let total = *monthly.get(key)?;
    let left = *limited.get(key)?;
    if !total.is_finite() || !left.is_finite() || total <= 0.0 {
        return None;
    }
    let used = (total - left).max(0.0);
    let remaining = remaining_from_amounts(Some(used), Some(total))?;
    Some(
        PercentLimit::new(id, title, Some(remaining))
            .with_resets(reset_ms)
            .with_window(monthly_window(reset_ms))
            .with_amounts(Some(used), Some(total), Some("credits")),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 真实响应形状（取自 OpenUsage 单测 `CopilotUsageMapperTests` + GitHub 公开样例字段）。
    const FIXTURE: &str = r#"
    {
      "copilot_plan": "pro",
      "quota_reset_date": "2025-12-01",
      "quota_snapshots": {
        "premium_interactions": {
          "entitlement": 100, "remaining": 75, "percent_remaining": 75,
          "unlimited": false, "overage_permitted": false, "overage_count": 0
        },
        "chat": { "entitlement": 0, "remaining": 0, "unlimited": true },
        "completions": { "entitlement": 50, "remaining": 40, "percent_remaining": 80 }
      }
    }"#;

    #[test]
    fn decodes_snapshots_with_remaining_percent_direction() {
        let decoded = decode(FIXTURE).unwrap();
        assert_eq!(
            decoded.balance.limits.len(),
            2,
            "unlimited / entitlement 0 的行不显示"
        );
        let premium = decoded.balance.limit("copilot-premium").unwrap();
        assert_eq!(premium.title, "Credits");
        assert!((premium.remaining.unwrap() - 0.75).abs() < 1e-9);
        assert_eq!(premium.used, Some(25.0));
        assert_eq!(premium.limit, Some(100.0));
        assert_eq!(premium.unit.as_deref(), Some("credits"));
        // 2025-12-01 00:00:00Z = 1_764_547_200_000
        assert_eq!(premium.resets_at_ms, Some(1_764_547_200_000));
        let window = premium.window.as_ref().unwrap();
        assert_eq!(window.kind, WindowKind::Monthly);
        assert_eq!(window.duration_secs, MONTH_SECS);
        let completions = decoded.balance.limit("copilot-completions").unwrap();
        assert_eq!(completions.remaining, Some(0.8));
        assert!(decoded.balance.limit("copilot-chat").is_none());
    }

    #[test]
    fn falls_back_to_entitlement_ratio_when_percent_missing() {
        let body = r#"{"copilot_plan":"pro","quota_snapshots":{"premium_interactions":{"entitlement":100,"remaining":25}}}"#;
        let decoded = decode(body).unwrap();
        let limit = &decoded.balance.limits[0];
        assert_eq!(limit.remaining, Some(0.25));
        assert_eq!(limit.used, Some(75.0));
        assert!(limit.window.is_none(), "没有重置时刻就没有窗口");
    }

    #[test]
    fn legacy_monthly_quotas_are_used_when_snapshots_empty() {
        let body = r#"{"limited_user_quotas":{"chat":45,"completions":100},"monthly_quotas":{"chat":50,"completions":100},"limited_user_reset_date":"2025-12-01T08:00:00Z"}"#;
        let decoded = decode(body).unwrap();
        assert_eq!(decoded.balance.limits.len(), 2);
        let chat = decoded.balance.limit("copilot-chat").unwrap();
        // limited_user_quotas 是「剩余」次数：45/50 → 剩余 90%，已用 5。
        assert_eq!(chat.remaining, Some(0.9));
        assert_eq!(chat.used, Some(5.0));
        assert_eq!(chat.limit, Some(50.0));
        assert_eq!(chat.resets_at_ms, Some(1_764_576_000_000));
    }

    #[test]
    fn token_based_billing_without_snapshots_keeps_credits_used() {
        let body = r#"{"token_based_billing":true,"quota_snapshots":{"premium_interactions":{"credits_used":12.5}}}"#;
        let decoded = decode(body).unwrap();
        let credits = decoded.balance.limit("copilot-credits").unwrap();
        assert_eq!(credits.remaining, None);
        assert_eq!(credits.used, Some(12.5));
        assert_eq!(credits.unit.as_deref(), Some("credits"));
    }

    #[test]
    fn account_without_quota_is_unavailable_but_empty_body_is_invalid() {
        let no_quota = r#"{"copilot_plan":"free","quota_snapshots":{"premium_interactions":{"unlimited":false,"entitlement":0}}}"#;
        assert_eq!(decode(no_quota).unwrap_err().kind_str(), "unavailable");
        assert_eq!(decode("{}").unwrap_err().kind_str(), "invalid");
        assert_eq!(decode("{oops").unwrap_err().kind_str(), "invalid");
        assert_eq!(
            decode("{\"quota_snapshots\":{\"premium_interactions\":{\"percent_remaining\":true}}}")
                .unwrap_err()
                .kind_str(),
            "invalid"
        );
    }
}
