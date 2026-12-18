//! Amp 额度解码（`POST https://ampcode.com/api/internal?userDisplayBalanceInfo`）—— 纯函数，离线可测。
//!
//! 端点 / 认证 / 响应形状来自 OpenUsage `Providers/Amp/AmpUsageClient.swift` + `AmpUsageMapper.swift`。
//! `result.displayText` 是 `amp usage` 打印的纯文本（可能带 `**` 加粗标记，先去掉）：
//! - `Amp <plan> Tier: agent usage $<left> of $<limit> remaining ..., orb usage <left>h of <limit>h ...
//!   - period YYYY-MM-DD to YYYY-MM-DD` → agent 金额窗口 / orb 小时窗口（周期日按 UTC 00:00）；
//! - `Amp Free: <pct>% remaining` 或 `$<left>/$<limit> remaining` → 每日百分比（无重置时刻）；
//! - `Individual credits: $<n> remaining` → `Balance.purchased`（USD，不伪造百分比行）。
//!
//! **非公开端点**；真实凭据未验证。凭据是 Amp 的 access token（OpenUsage 每 5 分钟用 refresh token 续期，
//! 我们只接 access token，不做自动续期）。

use std::collections::HashSet;

use serde_json::Value;
use yilan_core::billing::{Balance, PercentLimit, QuotaWindow, WindowKind};

use crate::decode::{invalid_json, parse_reset_date_ms, Decoded};
use crate::error::DecodeError;

/// 解析 `userDisplayBalanceInfo` 响应。
pub fn decode(body: &str) -> Result<Decoded, DecodeError> {
    let root: Value = serde_json::from_str(body).map_err(|_| invalid_json("Amp"))?;
    let text = root
        .pointer("/result/displayText")
        .and_then(Value::as_str)
        .ok_or_else(|| DecodeError::invalid("Amp 响应缺少 result.displayText"))?
        .replace("**", "");

    let mut limits = Vec::new();
    let mut purchased: Option<f64> = None;
    let mut seen = HashSet::new();

    for raw in text.lines() {
        let line = raw.trim();
        if let Some(rest) = line.strip_prefix("Amp ") {
            if let Some(after) = rest
                .split_once(" Tier: agent usage $")
                .map(|(_, tail)| tail)
            {
                let (left, after_left) = leading_number(after)
                    .ok_or_else(|| DecodeError::invalid("Amp agent usage 金额无法解析"))?;
                let after_of = after_left
                    .strip_prefix(" of $")
                    .ok_or_else(|| DecodeError::invalid("Amp agent usage 缺少 of $limit"))?;
                let (limit, after_limit) = leading_number(after_of)
                    .ok_or_else(|| DecodeError::invalid("Amp agent usage 上限无法解析"))?;
                if after_limit.trim_start().starts_with("remaining") && limit > 0.0 {
                    let period = parse_period(after_left);
                    if seen.insert("amp-agent") {
                        limits.push(amount_limit(
                            "amp-agent",
                            "Agent Usage",
                            left,
                            limit,
                            "currency",
                            period,
                        ));
                    }
                    if let Some(orb) = parse_orb(after_left) {
                        if seen.insert("amp-orb-hours") {
                            limits.push(amount_limit(
                                "amp-orb-hours",
                                "Orb Hours",
                                orb.0,
                                orb.1,
                                "count",
                                period,
                            ));
                        }
                    }
                }
            }
        }

        if let Some(at) = line.find("Amp Free: ") {
            let rest = &line[at + "Amp Free: ".len()..];
            if let Some(remaining) = parse_free(rest) {
                if seen.insert("amp-free") {
                    limits.push(PercentLimit::new("amp-free", "Amp Free", Some(remaining)));
                }
            }
        }

        if let Some(at) = line.find("Individual credits: $") {
            let rest = &line[at + "Individual credits: $".len()..];
            if purchased.is_none() {
                if let Some((credits, _)) = leading_number(rest) {
                    purchased = Some(credits);
                }
            }
        }
    }

    if limits.is_empty() && purchased.is_none() {
        return Err(DecodeError::invalid("Amp 响应里没有可识别的额度"));
    }
    let balance = Balance::usd().with_limits(limits).with_purchased(purchased);
    Ok(Decoded::new(balance))
}

/// 金额 / 数量窗口：`remaining = left / limit`，`used = limit - left`（≥0）。
fn amount_limit(
    id: &str,
    title: &str,
    left: f64,
    limit: f64,
    unit: &str,
    period: Option<(i64, i64)>,
) -> PercentLimit {
    let used = (limit - left).max(0.0);
    let mut limit = PercentLimit::new(id, title, Some(left / limit)).with_amounts(
        Some(used),
        Some(limit),
        Some(unit),
    );
    if let Some((start_ms, end_ms)) = period {
        let duration_secs = ((end_ms - start_ms) / 1_000).max(1);
        let window = QuotaWindow::new(WindowKind::from_secs(duration_secs), duration_secs, end_ms);
        limit = limit.with_resets(Some(end_ms)).with_window(Some(window));
    }
    limit
}

/// 解析 `Amp Free: ...` 的剩余比例：百分比形态或 `$left/$limit` 形态。
fn parse_free(rest: &str) -> Option<f64> {
    if let Some(after) = rest.strip_prefix('$') {
        let (left, after_left) = leading_number(after)?;
        let after_slash = after_left.trim_start().strip_prefix('/')?.trim_start();
        let after_dollar = after_slash.strip_prefix('$').unwrap_or(after_slash);
        let (limit, _) = leading_number(after_dollar)?;
        if limit <= 0.0 {
            return None;
        }
        return Some(left / limit);
    }
    let (percent, after) = leading_number(rest)?;
    if !after.trim_start().starts_with('%') {
        return None;
    }
    Some(percent / 100.0)
}

/// 解析 `orb usage <left>h of <limit>h`；缺失 / 形态不符 → `None`。
fn parse_orb(text: &str) -> Option<(f64, f64)> {
    let after = text.split_once("orb usage ")?.1;
    let (left, rest) = leading_number(after)?;
    let rest = rest.strip_prefix('h')?.trim_start();
    let rest = rest.strip_prefix("of ")?;
    let (limit, rest) = leading_number(rest)?;
    if !rest.starts_with('h') || limit <= 0.0 {
        return None;
    }
    Some((left, limit))
}

/// 从 `period YYYY-MM-DD to YYYY-MM-DD` 取周期起止（UTC 00:00 毫秒）。
fn parse_period(text: &str) -> Option<(i64, i64)> {
    let after = text.split_once("period ")?.1;
    let (start_text, rest) = after.split_once(" to ")?;
    let start = parse_reset_date_ms(start_text.get(..10)?)?;
    let end = parse_reset_date_ms(rest.get(..10)?)?;
    (end > start).then_some((start, end))
}

/// 取开头的数字（允许千分位逗号）；返回数值与剩余文本。
fn leading_number(text: &str) -> Option<(f64, &str)> {
    let end = text
        .char_indices()
        .take_while(|(_, ch)| ch.is_ascii_digit() || *ch == ',' || *ch == '.')
        .map(|(index, ch)| index + ch.len_utf8())
        .last()?;
    let (number, rest) = text.split_at(end);
    let value = number.replace(',', "").parse::<f64>().ok()?;
    value.is_finite().then_some((value, rest))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// OpenUsage `AmpProviderTests.megawatt` 的真实响应形状（邮箱 / 用户名已脱敏，补上 `Amp Free` 行覆盖三类）。
    const FIXTURE: &str = r#"{"ok":true,"result":{"displayText":"Signed in as amp@example.com (example)\nAmp Megawatt Tier: agent usage $19.98 of $20.00 remaining (100%), orb usage 737.6h of 750h a1.small orb hours remaining (98%) - period 2026-11-09 to 2026-12-09, ends in 29 days\nAmp Free: 61% remaining today (resets daily)\nIndividual credits: $57.45 remaining (auto-reload)"}}"#;

    fn decode_text(display: &str) -> Result<Decoded, DecodeError> {
        let body = serde_json::json!({"ok": true, "result": {"displayText": display}}).to_string();
        decode(&body)
    }

    #[test]
    fn decodes_tier_windows_orb_hours_free_and_credits() {
        let decoded = decode(FIXTURE).unwrap();
        let ids: Vec<&str> = decoded
            .balance
            .limits
            .iter()
            .map(|l| l.id.as_str())
            .collect();
        assert_eq!(ids, vec!["amp-agent", "amp-orb-hours", "amp-free"]);

        let agent = decoded.balance.limit("amp-agent").unwrap();
        assert!((agent.remaining.unwrap() - 0.999).abs() < 1e-9);
        assert!((agent.used.unwrap() - 0.02).abs() < 1e-9);
        assert_eq!(agent.limit, Some(20.0));
        assert_eq!(agent.unit.as_deref(), Some("currency"));
        let end = parse_reset_date_ms("2026-12-09").unwrap();
        assert_eq!(agent.resets_at_ms, Some(end));
        let window = agent.window.as_ref().unwrap();
        assert_eq!(window.kind, WindowKind::Monthly);
        assert_eq!(window.duration_secs, 30 * 86_400);
        assert_eq!(window.resets_at_ms, end);

        let orb = decoded.balance.limit("amp-orb-hours").unwrap();
        assert!((orb.remaining.unwrap() - 737.6 / 750.0).abs() < 1e-9);
        assert!((orb.used.unwrap() - 12.4).abs() < 1e-9);
        assert_eq!(orb.limit, Some(750.0));
        assert_eq!(orb.unit.as_deref(), Some("count"));
        assert_eq!(orb.resets_at_ms, Some(end));

        let free = decoded.balance.limit("amp-free").unwrap();
        assert_eq!(free.remaining, Some(0.61));
        assert_eq!(free.resets_at_ms, None, "Amp Free 不编造每日重置时刻");
        assert!(free.window.is_none());

        assert_eq!(decoded.balance.purchased, Some(57.45));
        assert_eq!(decoded.balance.currency, "USD");
    }

    #[test]
    fn free_dollar_form_and_zero_credits_are_kept() {
        let decoded = decode_text(
            "Signed in as a@b.c (x)\nAmp Free: $7.50/$10.00 remaining (replenishes +$0.42/hour)\nIndividual credits: $0 remaining",
        )
        .unwrap();
        let free = decoded.balance.limit("amp-free").unwrap();
        assert_eq!(free.remaining, Some(0.75));
        assert_eq!(decoded.balance.purchased, Some(0.0), "$0 余额仍是一行");
    }

    #[test]
    fn strips_markdown_bold_and_accepts_credits_only() {
        let decoded = decode_text("**Individual credits: $1,234.50 remaining**").unwrap();
        assert!(decoded.balance.limits.is_empty());
        assert_eq!(decoded.balance.purchased, Some(1234.5));
    }

    #[test]
    fn malformed_or_unrecognized_text_is_invalid() {
        for body in [
            "{}".to_string(),
            "not json".to_string(),
            r#"{"ok":true,"result":{}}"#.to_string(),
            r#"{"ok":true,"result":{"displayText":"Amp is down for maintenance"}}"#.to_string(),
            r#"{"ok":true,"result":{"displayText":"Amp X Tier: agent usage $abc of $20.00 remaining"}}"#.to_string(),
        ] {
            assert_eq!(decode(&body).unwrap_err().kind_str(), "invalid", "{body}");
        }
    }
}
