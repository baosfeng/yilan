//! DeepSeek 余额解码 —— 纯函数，离线可测。
//!
//! 余额型 provider（无窗口）：`balance_infos[]` 优先取 `currency == "USD"`，否则第一条。
//! 金额字段是**字符串**，解析失败必须报错（不得静默按 0）。

use serde::Deserialize;
use yilan_core::billing::Balance;

use crate::decode::{amount_text, invalid_json, Decoded};
use crate::error::DecodeError;

#[derive(Debug, Default, Deserialize)]
struct BalanceInfoDto {
    #[serde(default)]
    currency: Option<String>,
    #[serde(default)]
    total_balance: Option<String>,
    // 契约字段：暂不参与计算（余额只取 total_balance），保留以便设置页展示构成
    #[serde(default)]
    #[allow(dead_code)]
    granted_balance: Option<String>,
    #[serde(default)]
    #[allow(dead_code)]
    topped_up_balance: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct ResponseDto {
    #[serde(default)]
    is_available: Option<bool>,
    #[serde(default)]
    balance_infos: Option<Vec<BalanceInfoDto>>,
}

/// 解析 `GET /user/balance` 响应。
pub fn decode(body: &str) -> Result<Decoded, DecodeError> {
    let dto: ResponseDto = serde_json::from_str(body).map_err(|_| invalid_json("DeepSeek"))?;
    let infos = dto.balance_infos.unwrap_or_default();
    let Some(info) = infos
        .iter()
        .find(|info| is_currency(info.currency.as_deref(), "USD"))
        .or_else(|| infos.first())
    else {
        return Err(DecodeError::invalid("响应里没有 balance_infos"));
    };
    let total = amount_text(info.total_balance.as_deref())
        .ok_or_else(|| DecodeError::invalid("total_balance 无法解析"))?;
    let currency = info
        .currency
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("USD")
        .to_ascii_uppercase();
    let _ = dto.is_available;
    Ok(Decoded::new(
        Balance::new(currency).with_purchased(Some(total)),
    ))
}

fn is_currency(raw: Option<&str>, expected: &str) -> bool {
    raw.map(str::trim)
        .is_some_and(|value| value.eq_ignore_ascii_case(expected))
}

/// DeepSeek 的两条数据线（认证形态不同，端点也不同）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuthMode {
    /// `sk-` 前缀的 API Key：`GET https://api.deepseek.com/user/balance`。
    ApiKey,
    /// 浏览器会话串：`GET https://platform.deepseek.com/api/v0/usage/...`。
    Platform,
}

/// API Key 前缀（官方文档口径）。
pub const API_KEY_PREFIX: &str = "sk-";
/// 非 `sk-` 凭据至少这么长才当作会话串；更短的按误填处理，回退官方余额接口。
pub const PLATFORM_MIN_LEN: usize = 20;

/// 认证类型检测：`sk-` → 余额；够长的非 `sk-` 串 → 平台用量；空 / 超短 → 余额（安全默认）。
pub fn detect_mode(credential: &str) -> AuthMode {
    let value = credential.trim();
    if value.starts_with(API_KEY_PREFIX) || value.len() < PLATFORM_MIN_LEN {
        AuthMode::ApiKey
    } else {
        AuthMode::Platform
    }
}

/// 平台模式的凭据：浏览器会话 Bearer + 可选 Cookie（Cookie 会过期，可事后补填）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlatformCredential {
    pub token: String,
    pub cookie: Option<String>,
}

/// 解析平台凭据：支持 `token=<bearer>; cookie=<...>`、JSON `{"token","cookie"}`、单段会话串。
///
/// Cookie 值本身含 `=` 与 `;`，所以 `cookie=` 之后一律当作 Cookie 原文。
pub fn parse_platform_credential(raw: &str) -> PlatformCredential {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return PlatformCredential::default();
    }
    if let Some(credential) = parse_json_credential(trimmed) {
        return credential;
    }
    let (head, cookie) = match find_key(trimmed, "cookie") {
        Some(index) => {
            let value = trimmed[index + "cookie=".len()..]
                .trim()
                .trim_matches(';')
                .trim();
            (
                &trimmed[..index],
                Some(value.to_string()).filter(|value| !value.is_empty()),
            )
        }
        None => (trimmed, None),
    };
    let token = value_after(head, "token")
        .or_else(|| value_after(head, "bearer"))
        .map(|value| value.split(';').next().unwrap_or("").trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| head.trim().trim_start_matches("Bearer ").trim().to_string());
    PlatformCredential { token, cookie }
}

fn parse_json_credential(raw: &str) -> Option<PlatformCredential> {
    if !raw.starts_with('{') {
        return None;
    }
    let json: serde_json::Value = serde_json::from_str(raw).ok()?;
    let text = |key: &str| {
        json.get(key)
            .and_then(|value| value.as_str())
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
    };
    let token = text("token").or_else(|| text("bearer")).unwrap_or_default();
    let cookie = text("cookie");
    if token.is_empty() && cookie.is_none() {
        return None;
    }
    Some(PlatformCredential { token, cookie })
}

fn find_key(raw: &str, key: &str) -> Option<usize> {
    raw.to_ascii_lowercase().find(&format!("{key}="))
}

fn value_after<'a>(raw: &'a str, key: &str) -> Option<&'a str> {
    let index = find_key(raw, key)?;
    Some(raw[index + key.len() + 1..].trim_start_matches('=').trim())
}

#[cfg(test)]
pub(crate) const FIXTURE_CNY: &str = r#"
{
  "is_available": true,
  "balance_infos": [
    { "currency": "CNY", "total_balance": "110.00", "granted_balance": "10.00", "topped_up_balance": "100.00" }
  ]
}"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_domestic_cny_balance() {
        let decoded = decode(FIXTURE_CNY).unwrap();
        assert_eq!(decoded.balance.currency, "CNY");
        assert_eq!(decoded.balance.purchased, Some(110.0));
        assert!(decoded.balance.limits.is_empty(), "余额型没有窗口");
        assert!(decoded.balance.included.is_none());
    }

    #[test]
    fn usd_entry_wins_when_multiple() {
        let body = r#"{"balance_infos":[{"currency":"CNY","total_balance":"110"},{"currency":"USD","total_balance":"15.5"}]}"#;
        let decoded = decode(body).unwrap();
        assert_eq!(decoded.balance.currency, "USD");
        assert_eq!(decoded.balance.purchased, Some(15.5));
    }

    #[test]
    fn bad_amount_is_an_error_not_zero() {
        let body = r#"{"balance_infos":[{"currency":"CNY","total_balance":"not-a-number"}]}"#;
        assert_eq!(decode(body).unwrap_err().kind_str(), "invalid");
    }

    #[test]
    fn missing_infos_or_broken_json_is_invalid() {
        assert_eq!(
            decode("{\"balance_infos\":[]}").unwrap_err().kind_str(),
            "invalid"
        );
        assert_eq!(decode("{}").unwrap_err().kind_str(), "invalid");
        assert_eq!(decode("[]").unwrap_err().kind_str(), "invalid");
    }

    #[test]
    fn auth_mode_by_prefix_and_length() {
        assert_eq!(detect_mode("sk-abcdef1234567890"), AuthMode::ApiKey);
        assert_eq!(detect_mode("  sk-abc  "), AuthMode::ApiKey);
        assert_eq!(detect_mode(""), AuthMode::ApiKey);
        assert_eq!(detect_mode("short"), AuthMode::ApiKey);
        let session = "a".repeat(40);
        assert_eq!(detect_mode(&session), AuthMode::Platform);
        assert_eq!(detect_mode(&format!("token={session}")), AuthMode::Platform);
    }

    #[test]
    fn platform_credential_token_and_cookie() {
        let parsed = parse_platform_credential("token=tok-abc; cookie=smidV2=1; HWWAFSESID=2");
        assert_eq!(parsed.token, "tok-abc");
        assert_eq!(parsed.cookie.as_deref(), Some("smidV2=1; HWWAFSESID=2"));

        let single = parse_platform_credential("opaque-session-token");
        assert_eq!(single.token, "opaque-session-token");
        assert!(single.cookie.is_none());

        let json = parse_platform_credential(r#"{"token":"tok","cookie":"a=1"}"#);
        assert_eq!(json.token, "tok");
        assert_eq!(json.cookie.as_deref(), Some("a=1"));

        let bearer = parse_platform_credential("Bearer tok-xyz");
        assert_eq!(bearer.token, "tok-xyz");
        assert!(parse_platform_credential("   ").token.is_empty());
    }
}
