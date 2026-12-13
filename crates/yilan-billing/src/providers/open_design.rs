//! Open Design 编码计划额度解码 —— 纯函数，离线可测。
//!
//! 两步请求：先 `/api/v1/workspaces` 取 `items[0].workspaceId`，再
//! `/api/v1/workspaces/{id}/billing/coding-plan-usage`。
//! `windows[]` 全是字符串金额；`limitCredits` 缺失 / ≤0 → 剩余**不可得**（不是 0%）。

use serde::Deserialize;
use yilan_core::billing::{Balance, PercentLimit, QuotaWindow};

use crate::decode::{amount_value, invalid_json, parse_rfc3339_ms, Decoded};
use crate::error::DecodeError;

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WorkspaceItemDto {
    #[serde(default)]
    workspace_id: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct WorkspaceListDto {
    #[serde(default)]
    items: Option<Vec<WorkspaceItemDto>>,
}

/// 解析工作区列表，取第一个 workspaceId。
pub fn decode_workspace_id(body: &str) -> Result<String, DecodeError> {
    let dto: WorkspaceListDto =
        serde_json::from_str(body).map_err(|_| invalid_json("Open Design 工作区列表"))?;
    dto.items
        .unwrap_or_default()
        .into_iter()
        .find_map(|item| item.workspace_id.filter(|id| !id.trim().is_empty()))
        .ok_or_else(|| DecodeError::invalid("账号下没有可用工作区"))
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WindowDto {
    #[serde(default)]
    policy_id: Option<String>,
    #[serde(default)]
    duration_seconds: Option<serde_json::Value>,
    #[serde(default)]
    used_credits: Option<serde_json::Value>,
    #[serde(default)]
    limit_credits: Option<serde_json::Value>,
    #[serde(default)]
    remaining_credits: Option<serde_json::Value>,
    #[serde(default)]
    resets_at: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct CodingPlanDto {
    #[serde(default)]
    eligible: Option<bool>,
    #[serde(default)]
    windows: Option<Vec<WindowDto>>,
}

/// 解析编码计划额度响应。
pub fn decode(body: &str) -> Result<Decoded, DecodeError> {
    let dto: CodingPlanDto = serde_json::from_str(body).map_err(|_| invalid_json("Open Design"))?;
    if dto.eligible != Some(true) {
        return Err(DecodeError::forbidden("当前账号未开通编码计划"));
    }
    let mut limits = Vec::new();
    for (index, window) in dto.windows.unwrap_or_default().iter().enumerate() {
        let used = amount_value(window.used_credits.as_ref());
        let limit = amount_value(window.limit_credits.as_ref());
        let remaining = amount_value(window.remaining_credits.as_ref())
            .or_else(|| limit.map(|limit| (limit - used.unwrap_or(0.0)).max(0.0)));
        let duration = amount_value(window.duration_seconds.as_ref())
            .map(|value| value.round() as i64)
            .filter(|value| *value > 0);
        let resets_at_ms = window.resets_at.as_deref().and_then(parse_rfc3339_ms);
        let quota_window = duration
            .zip(resets_at_ms)
            .map(|(duration, resets_at_ms)| QuotaWindow::from_secs(duration, resets_at_ms));
        let title = quota_window
            .as_ref()
            .map(QuotaWindow::title)
            .unwrap_or_else(|| "额度".to_string());
        let id = window
            .policy_id
            .as_ref()
            .map(|id| id.trim().to_string())
            .filter(|id| !id.is_empty())
            .unwrap_or_else(|| format!("window-{index}"));
        limits.push(
            PercentLimit::new(id, title, remaining_fraction(remaining, limit))
                .with_resets(resets_at_ms)
                .with_window(quota_window)
                .with_amounts(used, limit, Some("credits")),
        );
    }
    if limits.is_empty() {
        return Err(DecodeError::invalid("编码计划没有额度窗口"));
    }
    Ok(Decoded::new(Balance::usd().with_limits(limits)))
}

/// 剩余 credits / 上限 → 剩余比例；任一端缺失或分母非正 → `None`（不可得）。
fn remaining_fraction(remaining: Option<f64>, limit: Option<f64>) -> Option<f64> {
    let remaining = remaining.filter(|value| value.is_finite())?;
    let limit = limit.filter(|value| value.is_finite() && *value > 0.0)?;
    Some((remaining / limit).clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use yilan_core::billing::WindowKind;

    #[test]
    fn workspace_id_is_first_item() {
        let body = r#"{"items":[{"workspaceId":"ws-1","name":"a"},{"workspaceId":"ws-2"}]}"#;
        assert_eq!(decode_workspace_id(body).unwrap(), "ws-1");
        assert_eq!(
            decode_workspace_id(r#"{"items":[]}"#)
                .unwrap_err()
                .kind_str(),
            "invalid"
        );
        assert_eq!(
            decode_workspace_id("{oops").unwrap_err().kind_str(),
            "invalid"
        );
    }

    #[test]
    fn decodes_string_amounts_and_titles() {
        let body = r#"{"eligible":true,"windows":[
          {"policyId":"p5h","durationSeconds":"18000","usedCredits":"10","limitCredits":"100","remainingCredits":"90","resetsAt":"2025-11-15T20:00:00Z"},
          {"policyId":"pweek","durationSeconds":"604800","usedCredits":"20","limitCredits":"200","resetsAt":"2025-11-20T08:00:00Z"}
        ]}"#;
        let decoded = decode(body).unwrap();
        assert_eq!(decoded.balance.limits.len(), 2);
        let session = decoded.balance.limit("p5h").unwrap();
        assert_eq!(session.remaining, Some(0.9));
        assert_eq!(session.title, "5 小时");
        assert_eq!(session.unit.as_deref(), Some("credits"));
        assert_eq!(session.window.as_ref().unwrap().kind, WindowKind::Session);

        let weekly = decoded.balance.limit("pweek").unwrap();
        assert_eq!(
            weekly.remaining,
            Some(0.9),
            "缺 remainingCredits 时按 limit - used 推算"
        );
        assert_eq!(weekly.window.as_ref().unwrap().kind, WindowKind::Weekly);
    }

    #[test]
    fn zero_or_missing_limit_is_unavailable_not_zero() {
        let body = r#"{"eligible":true,"windows":[
          {"policyId":"a","durationSeconds":"18000","usedCredits":"5","limitCredits":"0"},
          {"policyId":"b","durationSeconds":"18000","usedCredits":"5"},
          {"policyId":"c","durationSeconds":"18000","usedCredits":"5","limitCredits":"10","remainingCredits":"10"}
        ]}"#;
        let decoded = decode(body).unwrap();
        assert_eq!(decoded.balance.limit("a").unwrap().remaining, None);
        assert_eq!(decoded.balance.limit("b").unwrap().remaining, None);
        assert_eq!(decoded.balance.limit("c").unwrap().remaining, Some(1.0));
    }

    #[test]
    fn ineligible_account_is_forbidden() {
        let error = decode(r#"{"eligible":false,"windows":[]}"#).unwrap_err();
        assert_eq!(error.kind_str(), "forbidden");
        assert_eq!(error.message(), "当前账号未开通编码计划");
    }

    #[test]
    fn broken_json_is_invalid() {
        assert_eq!(decode("{").unwrap_err().kind_str(), "invalid");
        assert_eq!(
            decode(r#"{"eligible":true,"windows":[]}"#)
                .unwrap_err()
                .kind_str(),
            "invalid"
        );
    }
}
