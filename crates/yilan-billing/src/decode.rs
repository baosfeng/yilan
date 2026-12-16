//! 解码产物与通用解析工具（纯函数）。

use yilan_core::billing::{Balance, QuotaWindow, WindowKind};

use crate::error::DecodeError;

/// 一家 provider 一次拉取的结果。
#[derive(Clone, Debug, PartialEq)]
pub struct Decoded {
    pub balance: Balance,
    /// 用量明细（只有 Ollama 会填）。
    pub usage: Option<Usage>,
    /// 相对秒的重置兜底：decode 时没有时钟，由调用方折算成绝对时刻。
    pub relative_resets: Vec<RelativeReset>,
}

impl Decoded {
    pub fn new(balance: Balance) -> Self {
        Self {
            balance,
            usage: None,
            relative_resets: Vec::new(),
        }
    }

    pub fn with_usage(mut self, usage: Option<Usage>) -> Self {
        self.usage = usage;
        self
    }

    pub fn with_relative_reset(mut self, reset: RelativeReset) -> Self {
        self.relative_resets.push(reset);
        self
    }

    /// 把相对秒（`reset_after_seconds` / `resetInSec`）折算成绝对时刻。
    pub fn resolve_relative_resets(mut self, now_ms: i64) -> Self {
        for reset in std::mem::take(&mut self.relative_resets) {
            let resets_at_ms = now_ms.saturating_add(reset.after_secs.max(0).saturating_mul(1_000));
            if let Some(limit) = self
                .balance
                .limits
                .iter_mut()
                .find(|limit| limit.id == reset.limit_id)
            {
                limit.resets_at_ms = Some(resets_at_ms);
                if let Some(duration) = reset.duration_secs {
                    let kind = reset
                        .kind
                        .unwrap_or_else(|| WindowKind::from_secs(duration));
                    limit.window = Some(QuotaWindow::new(kind, duration, resets_at_ms));
                }
            }
        }
        self
    }
}

/// 相对秒的重置兜底。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RelativeReset {
    /// 对应的 `PercentLimit.id`。
    pub limit_id: String,
    /// 距现在多少秒重置。
    pub after_secs: i64,
    /// 窗口时长（服务端给了才有）。
    pub duration_secs: Option<i64>,
    /// 窗口种类覆盖（缺省按时长推断）。
    pub kind: Option<WindowKind>,
}

/// 用量时间范围。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UsageRange {
    Last24Hours,
    Last7Days,
    Last30Days,
}

impl UsageRange {
    pub fn as_str(self) -> &'static str {
        match self {
            UsageRange::Last24Hours => "24h",
            UsageRange::Last7Days => "7d",
            UsageRange::Last30Days => "30d",
        }
    }

    /// 从命令入参解析；非法值回退 24h。
    pub fn parse(raw: &str) -> Self {
        match raw.trim() {
            "7d" => UsageRange::Last7Days,
            "30d" => UsageRange::Last30Days,
            _ => UsageRange::Last24Hours,
        }
    }
}

/// 用量聚合（Ollama `/api/usage`）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Usage {
    pub range: String,
    /// `hour` / `day`。
    pub granularity: String,
    pub from_ms: i64,
    pub until_ms: i64,
    pub totals: UsageMetrics,
    pub groups: Vec<UsageGroup>,
    pub buckets: Vec<UsageBucket>,
}

/// 一组用量指标（总额或单个分桶）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UsageMetrics {
    pub request_count: u64,
    pub usage_usd: Option<f64>,
    pub input_tokens: Option<u64>,
    pub cached_input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    /// 未识别键的合计（DeepSeek 平台 usage 是开放 map，未知键不丢、归这里）。
    pub other: f64,
}

/// 按模型分组的用量。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UsageGroup {
    pub model: String,
    pub request_count: u64,
    pub usage_usd: Option<f64>,
    pub input_tokens: Option<u64>,
    pub cached_input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
}

/// 用量分桶。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UsageBucket {
    pub from_ms: i64,
    pub until_ms: i64,
    pub partial: bool,
    pub metrics: UsageMetrics,
    pub groups: Vec<UsageGroup>,
}

/// RFC3339 → 毫秒（兼容带/不带小数秒与偏移）。
pub fn parse_rfc3339_ms(raw: &str) -> Option<i64> {
    let value = raw.trim();
    if value.is_empty() {
        return None;
    }
    use time::format_description::well_known::Rfc3339;
    let parsed = time::OffsetDateTime::parse(value, &Rfc3339).ok()?;
    let seconds = parsed.unix_timestamp();
    let millis = i64::from(parsed.nanosecond()) / 1_000_000;
    Some(seconds.saturating_mul(1_000).saturating_add(millis))
}

/// 重置日期：RFC3339 或仅日期 `YYYY-MM-DD`（按 UTC 00:00 计）。
/// Copilot 的 `quota_reset_date` 两种形态都可能出现。
pub fn parse_reset_date_ms(raw: &str) -> Option<i64> {
    let value = raw.trim();
    if let Some(ms) = parse_rfc3339_ms(value) {
        return Some(ms);
    }
    let bytes = value.as_bytes();
    let date_only = bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes
            .iter()
            .enumerate()
            .all(|(index, byte)| index == 4 || index == 7 || byte.is_ascii_digit());
    if date_only {
        return parse_rfc3339_ms(&format!("{value}T00:00:00Z"));
    }
    None
}

/// epoch 秒或毫秒 → 毫秒（防御式：> 1e11 视为已是毫秒）。
pub fn epoch_to_ms(value: f64) -> Option<i64> {
    if !value.is_finite() || value <= 0.0 {
        return None;
    }
    let millis = if value > 1e11 { value } else { value * 1_000.0 };
    Some(millis.round() as i64)
}

/// 防御式解析字符串金额（空串 / 非法 / 非有限 → `None`）。
pub fn amount_text(raw: Option<&str>) -> Option<f64> {
    let value = raw?.trim();
    if value.is_empty() {
        return None;
    }
    value.parse::<f64>().ok().filter(|value| value.is_finite())
}

/// 防御式解析 `serde_json::Value` 金额（字符串或数字都接受）。
pub fn amount_value(raw: Option<&serde_json::Value>) -> Option<f64> {
    match raw? {
        serde_json::Value::Number(number) => number.as_f64().filter(|value| value.is_finite()),
        serde_json::Value::String(text) => amount_text(Some(text)),
        _ => None,
    }
}

/// 数值 → u64（负数 / 非整按 0）。
pub fn count_value(raw: Option<&serde_json::Value>) -> Option<u64> {
    match raw? {
        serde_json::Value::Number(number) => number
            .as_u64()
            .or_else(|| number.as_f64().map(|v| v.max(0.0) as u64)),
        _ => None,
    }
}

/// 坏 JSON 的统一错误文案（不吞服务端内容，避免凭据泄漏）。
pub fn invalid_json(provider: &str) -> DecodeError {
    DecodeError::invalid(format!("{provider} 响应不是合法 JSON（接口可能已变更）"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use yilan_core::billing::PercentLimit;

    #[test]
    fn rfc3339_with_and_without_fraction() {
        assert_eq!(
            parse_rfc3339_ms("2025-11-15T20:00:00Z"),
            Some(1_763_236_800_000)
        );
        assert_eq!(
            parse_rfc3339_ms("2025-11-15T20:00:00.250Z"),
            Some(1_763_236_800_250)
        );
        assert_eq!(
            parse_rfc3339_ms("2025-11-15T20:00:00+08:00"),
            Some(1_763_208_000_000)
        );
        assert_eq!(parse_rfc3339_ms("not-a-time"), None);
        assert_eq!(parse_rfc3339_ms(""), None);
    }

    #[test]
    fn reset_date_accepts_rfc3339_and_date_only() {
        assert_eq!(
            parse_reset_date_ms("2025-12-01"),
            Some(1_764_547_200_000),
            "仅日期按 UTC 00:00"
        );
        assert_eq!(
            parse_reset_date_ms("2025-12-01T08:00:00Z"),
            Some(1_764_576_000_000)
        );
        assert_eq!(parse_reset_date_ms("2025-13-01"), None);
        assert_eq!(parse_reset_date_ms("nope"), None);
        assert_eq!(parse_reset_date_ms(""), None);
    }

    #[test]
    fn epoch_seconds_and_millis() {
        assert_eq!(epoch_to_ms(1_763_236_800.0), Some(1_763_236_800_000));
        assert_eq!(epoch_to_ms(1_763_236_800_000.0), Some(1_763_236_800_000));
        assert_eq!(epoch_to_ms(0.0), None);
        assert_eq!(epoch_to_ms(f64::NAN), None);
    }

    #[test]
    fn amount_parsing_is_defensive() {
        assert_eq!(amount_text(Some(" 110.00 ")), Some(110.0));
        assert_eq!(amount_text(Some("")), None);
        assert_eq!(amount_text(Some("abc")), None);
        assert_eq!(amount_text(Some("NaN")), None);
        let json: serde_json::Value = serde_json::json!({"a": "1.5", "b": 2, "c": true});
        assert_eq!(amount_value(json.get("a")), Some(1.5));
        assert_eq!(amount_value(json.get("b")), Some(2.0));
        assert_eq!(amount_value(json.get("c")), None);
    }

    #[test]
    fn relative_resets_fill_absolute_time() {
        let balance =
            Balance::usd().with_limits(vec![PercentLimit::new("session", "5 小时", Some(0.5))]);
        let decoded = Decoded::new(balance)
            .with_relative_reset(RelativeReset {
                limit_id: "session".to_string(),
                after_secs: 3_600,
                duration_secs: Some(18_000),
                kind: None,
            })
            .resolve_relative_resets(1_000_000);
        let limit = decoded.balance.limit("session").unwrap();
        assert_eq!(limit.resets_at_ms, Some(1_000_000 + 3_600_000));
        assert_eq!(limit.window.as_ref().unwrap().kind, WindowKind::Session);
        assert!(decoded.relative_resets.is_empty());
    }
}
