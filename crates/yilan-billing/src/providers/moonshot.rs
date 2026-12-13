//! Moonshot / Kimi 余额解码 —— 纯函数，离线可测。
//!
//! 余额 = `data.available_balance`；`code != 0` 或 `status == false` 明确报错（不返回 0）。
//! 接口不返回币种：由实例 baseURL 决定（`*.moonshot.ai` → USD，其余 → CNY）。

use serde::Deserialize;
use yilan_core::billing::Balance;

use crate::decode::{invalid_json, Decoded};
use crate::error::DecodeError;

#[derive(Debug, Default, Deserialize)]
struct PayloadDto {
    #[serde(default)]
    available_balance: Option<f64>,
    #[serde(default)]
    voucher_balance: Option<f64>,
    #[serde(default)]
    cash_balance: Option<f64>,
}

#[derive(Debug, Default, Deserialize)]
struct ResponseDto {
    #[serde(default)]
    code: Option<i64>,
    #[serde(default)]
    status: Option<bool>,
    #[serde(default)]
    data: Option<PayloadDto>,
}

/// 国内站默认（CNY）。
pub fn decode(body: &str) -> Result<Decoded, DecodeError> {
    decode_for(body, "CNY")
}

/// 按站点币种解码（国际站传 "USD"）。
pub fn decode_for(body: &str, currency: &str) -> Result<Decoded, DecodeError> {
    let dto: ResponseDto = serde_json::from_str(body).map_err(|_| invalid_json("Moonshot"))?;
    if let Some(code) = dto.code.filter(|code| *code != 0) {
        return Err(DecodeError::invalid(format!("接口返回错误码 {code}")));
    }
    if dto.status == Some(false) {
        return Err(DecodeError::invalid("接口返回 status=false"));
    }
    let payload = dto
        .data
        .ok_or_else(|| DecodeError::invalid("响应里没有 data"))?;
    let available = payload
        .available_balance
        .filter(|value| value.is_finite())
        .ok_or_else(|| DecodeError::invalid("响应里没有有效的 data.available_balance"))?;
    let _ = (payload.voucher_balance, payload.cash_balance);
    Ok(Decoded::new(
        Balance::new(currency.to_ascii_uppercase()).with_purchased(Some(available)),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_domestic_and_international() {
        let domestic = decode(r#"{"code":0,"status":true,"data":{"available_balance":100.5,"voucher_balance":10,"cash_balance":90.5}}"#).unwrap();
        assert_eq!(domestic.balance.currency, "CNY");
        assert_eq!(domestic.balance.purchased, Some(100.5));

        let international = decode_for(
            r#"{"code":0,"status":true,"data":{"available_balance":12.25}}"#,
            "USD",
        )
        .unwrap();
        assert_eq!(international.balance.currency, "USD");
        assert_eq!(international.balance.purchased, Some(12.25));
    }

    #[test]
    fn business_code_and_status_fail_loudly() {
        assert_eq!(
            decode(r#"{"code":42,"data":{"available_balance":1}}"#)
                .unwrap_err()
                .kind_str(),
            "invalid"
        );
        assert_eq!(
            decode(r#"{"code":0,"status":false,"data":{"available_balance":1}}"#)
                .unwrap_err()
                .kind_str(),
            "invalid"
        );
        assert_eq!(
            decode(r#"{"code":0,"status":true,"data":{}}"#)
                .unwrap_err()
                .kind_str(),
            "invalid"
        );
    }

    #[test]
    fn broken_json_is_invalid() {
        assert_eq!(
            decode("<html>401</html>").unwrap_err().kind_str(),
            "invalid"
        );
    }
}
