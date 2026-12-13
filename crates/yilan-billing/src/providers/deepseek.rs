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
}
