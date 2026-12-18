//! Devin 额度解码（Connect RPC `GetUserStatus`）—— 纯函数，离线可测。
//!
//! 端点 / 认证 / 响应形状来自 OpenUsage `Providers/Devin/DevinUsageClient.swift` + `DevinUsageMapper.swift`。
//! **非公开端点**（Devin CLI 自己的服务器 `server.codeium.com`），真实凭据未验证。
//!
//! `userStatus.planStatus` 是 proto3 JSON：百分比字段是**剩余**百分比（0..100），数字可能是字符串；
//! proto3 会省略 0 值——有 reset 没有 share 视为剩余 0；字段存在但读不出数字 = `invalid`。
//! `hideDailyQuota=true` 时 OpenUsage 只展示一条 Weekly（有 weekly 用 weekly，否则用 daily 的比例去掉 reset）。
//! `overageBalanceMicros` → `Balance.purchased`（USD，负数按 0）。

use serde_json::{Map, Value};
use yilan_core::billing::{Balance, PercentLimit, QuotaWindow, WindowKind};

use crate::decode::{amount_value, epoch_to_ms, invalid_json, Decoded};
use crate::error::DecodeError;

/// 解析 `GetUserStatus` 响应。
pub fn decode(body: &str) -> Result<Decoded, DecodeError> {
    let root: Value = serde_json::from_str(body).map_err(|_| invalid_json("Devin"))?;
    let user = root
        .get("userStatus")
        .and_then(Value::as_object)
        .ok_or_else(|| DecodeError::invalid("Devin 响应缺少 userStatus"))?;
    let empty = Map::new();
    let plan = user
        .get("planStatus")
        .and_then(Value::as_object)
        .unwrap_or(&empty);
    let plan_info = plan.get("planInfo").and_then(Value::as_object);
    let hide_daily = plan_info
        .and_then(|info| info.get("hideDailyQuota"))
        .and_then(Value::as_bool)
        == Some(true);

    let daily = quota(plan, "dailyQuotaRemainingPercent", "dailyQuotaResetAtUnix")?;
    let weekly = quota(
        plan,
        "weeklyQuotaRemainingPercent",
        "weeklyQuotaResetAtUnix",
    )?;
    let mut limits = Vec::new();
    if hide_daily {
        let shown = weekly.clone().or_else(|| {
            daily.clone().map(|quota| Quota {
                resets_at_ms: None,
                ..quota
            })
        });
        if let Some(quota) = shown {
            limits.push(percent_limit(
                "devin-weekly",
                "每周",
                quota,
                604_800,
                WindowKind::Weekly,
            ));
        }
    } else {
        if let Some(quota) = daily {
            limits.push(percent_limit(
                "devin-daily",
                "每日",
                quota,
                86_400,
                WindowKind::Daily,
            ));
        }
        if let Some(quota) = weekly {
            limits.push(percent_limit(
                "devin-weekly",
                "每周",
                quota,
                604_800,
                WindowKind::Weekly,
            ));
        }
    }

    let purchased = plan
        .get("overageBalanceMicros")
        .and_then(|value| amount_value(Some(value)))
        .filter(|value| value.is_finite())
        .map(|micros| micros.max(0.0) / 1_000_000.0);
    if limits.is_empty() && purchased.is_none() {
        return Err(DecodeError::unavailable("当前账号没有可展示的 Devin 额度"));
    }
    let balance = Balance::usd().with_limits(limits).with_purchased(purchased);
    Ok(Decoded::new(balance))
}

#[derive(Clone)]
struct Quota {
    /// 剩余比例 0..1（来自剩余百分比 / 100）。
    remaining: f64,
    resets_at_ms: Option<i64>,
}

fn quota(
    plan: &Map<String, Value>,
    remaining_key: &str,
    reset_key: &str,
) -> Result<Option<Quota>, DecodeError> {
    let resets_at_ms = plan
        .get(reset_key)
        .and_then(|value| amount_value(Some(value)))
        .and_then(epoch_to_ms);
    let Some(value) = plan.get(remaining_key) else {
        return Ok(resets_at_ms.map(|ms| Quota {
            remaining: 0.0,
            resets_at_ms: Some(ms),
        }));
    };
    let remaining = amount_value(Some(value))
        .ok_or_else(|| DecodeError::invalid(format!("Devin 的 {remaining_key} 不是数字")))?;
    Ok(Some(Quota {
        remaining: remaining / 100.0,
        resets_at_ms,
    }))
}

fn percent_limit(
    id: &str,
    title: &str,
    quota: Quota,
    duration_secs: i64,
    kind: WindowKind,
) -> PercentLimit {
    let window = quota
        .resets_at_ms
        .map(|ms| QuotaWindow::new(kind, duration_secs, ms));
    PercentLimit::new(id, title, Some(quota.remaining))
        .with_resets(quota.resets_at_ms)
        .with_window(window)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wrap(plan_status: &str) -> String {
        format!(r#"{{"userStatus":{{"planStatus":{plan_status}}}}}"#)
    }

    const DAILY_RESET: i64 = 1_774_080_000_000;
    const WEEKLY_RESET: i64 = 1_774_166_400_000;

    #[test]
    fn maps_daily_weekly_remaining_and_overage_balance() {
        // OpenUsage `DevinUsageMapperTests.testMapsThePlanBothQuotasAsUsedAndTheBalanceInDollars` 形状。
        let body = wrap(
            r#"{"planInfo":{"planName":" Max ","billingStrategy":"BILLING_STRATEGY_QUOTA"},
             "dailyQuotaRemainingPercent":100,"weeklyQuotaRemainingPercent":40,"overageBalanceMicros":"964220000",
             "dailyQuotaResetAtUnix":"1774080000","weeklyQuotaResetAtUnix":"1774166400"}"#,
        );
        let decoded = decode(&body).unwrap();
        let daily = decoded.balance.limit("devin-daily").unwrap();
        assert_eq!(daily.remaining, Some(1.0));
        assert_eq!(daily.resets_at_ms, Some(DAILY_RESET));
        assert_eq!(daily.window.as_ref().unwrap().kind, WindowKind::Daily);
        let weekly = decoded.balance.limit("devin-weekly").unwrap();
        assert_eq!(weekly.remaining, Some(0.4));
        assert_eq!(weekly.resets_at_ms, Some(WEEKLY_RESET));
        assert_eq!(weekly.window.as_ref().unwrap().duration_secs, 604_800);
        assert_eq!(decoded.balance.purchased, Some(964.22));
    }

    #[test]
    fn zero_or_negative_overage_is_zero_and_zero_fields_are_kept_as_absent() {
        let decoded = decode(&wrap(
            r#"{"weeklyQuotaRemainingPercent":40,"overageBalanceMicros":"-44347"}"#,
        ))
        .unwrap();
        assert_eq!(decoded.balance.purchased, Some(0.0));
        assert_eq!(decoded.balance.limit("devin-daily"), None);
        let zero = decode(&wrap(r#"{"dailyQuotaRemainingPercent":0}"#)).unwrap();
        assert_eq!(
            zero.balance.limit("devin-daily").unwrap().remaining,
            Some(0.0)
        );
    }

    #[test]
    fn hidden_daily_quota_uses_weekly_or_daily_without_reset() {
        let hidden = decode(&wrap(
            r#"{"planInfo":{"planName":"Pro","hideDailyQuota":true},"dailyQuotaRemainingPercent":30,"dailyQuotaResetAtUnix":"1774080000"}"#,
        ))
        .unwrap();
        let ids: Vec<&str> = hidden
            .balance
            .limits
            .iter()
            .map(|l| l.id.as_str())
            .collect();
        assert_eq!(ids, vec!["devin-weekly"]);
        let weekly = hidden.balance.limit("devin-weekly").unwrap();
        assert_eq!(weekly.remaining, Some(0.3));
        assert_eq!(weekly.resets_at_ms, None, "借用的 daily 行去掉 reset");
        assert!(weekly.window.is_none());

        let has_weekly = decode(&wrap(
            r#"{"planInfo":{"hideDailyQuota":true},"dailyQuotaRemainingPercent":30,"dailyQuotaResetAtUnix":"1774080000","weeklyQuotaRemainingPercent":40,"weeklyQuotaResetAtUnix":"1774166400"}"#,
        ))
        .unwrap();
        let weekly = has_weekly.balance.limit("devin-weekly").unwrap();
        assert_eq!(weekly.remaining, Some(0.4));
        assert_eq!(weekly.resets_at_ms, Some(WEEKLY_RESET));
    }

    #[test]
    fn omitted_share_with_reset_is_used_up_but_unreadable_share_is_invalid() {
        let used_up = decode(&wrap(
            r#"{"dailyQuotaRemainingPercent":100,"dailyQuotaResetAtUnix":"1774080000","weeklyQuotaResetAtUnix":"1774166400"}"#,
        ))
        .unwrap();
        let weekly = used_up.balance.limit("devin-weekly").unwrap();
        assert_eq!(weekly.remaining, Some(0.0));
        assert_eq!(weekly.resets_at_ms, Some(WEEKLY_RESET));

        for key in ["dailyQuotaRemainingPercent", "weeklyQuotaRemainingPercent"] {
            for malformed in ["\"abc\"", "true", "{}"] {
                let body = wrap(&format!(r#"{{"{key}":{malformed}}}"#));
                assert_eq!(
                    decode(&body).unwrap_err().kind_str(),
                    "invalid",
                    "{key}: {malformed}"
                );
            }
        }
    }

    #[test]
    fn no_quota_no_balance_is_unavailable_and_missing_user_status_is_invalid() {
        let none = decode(&wrap(r#"{"planInfo":{"planName":"Max"}}"#)).unwrap_err();
        assert_eq!(none.kind_str(), "unavailable");
        assert_eq!(
            decode(r#"{"code":"internal"}"#).unwrap_err().kind_str(),
            "invalid"
        );
        assert_eq!(decode("{}").unwrap_err().kind_str(), "invalid");
        assert_eq!(decode("not json").unwrap_err().kind_str(), "invalid");
    }
}
