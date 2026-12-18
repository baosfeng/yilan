//! Muse Code 额度解码（`POST https://api.meta.ai/muse-code/key`）—— 纯函数，离线可测。
//!
//! 端点 / 认证 / 响应形状来自 OpenUsage `Providers/Muse/MuseUsageClient.swift` + `MuseUsageMapper.swift`。
//! **非公开端点**（Muse CLI 启动时用的请求），真实凭据未验证。
//!
//! 响应里还带账号的 Model API key（`api_key`）——本模块的 DTO **不声明该字段**，解码产物与错误文案都不含它。
//! `subs_usage` 在套餐首次使用前 / 5 小时窗口空闲时可能整体缺失：该口径下两个窗口按已用 0%（remaining=1.0）处理
//! （OpenUsage 还会沿用上一轮缓存值；纯函数解码拿不到上一轮，见分项文档「未做」）。

use serde::Deserialize;
use yilan_core::billing::{Balance, PercentLimit, QuotaWindow, WindowKind};

use crate::decode::{epoch_to_ms, invalid_json, Decoded};
use crate::error::DecodeError;

const DEFAULT_SESSION_SECS: i64 = 300 * 60;
const WEEK_SECS: i64 = 604_800;

#[derive(Debug, Default, Deserialize)]
struct WindowDto {
    used_percent: f64,
    #[serde(default)]
    resets_at: Option<f64>,
    #[serde(default)]
    window_duration_mins: Option<f64>,
}

#[derive(Debug, Default, Deserialize)]
struct UsageDto {
    #[serde(default)]
    window: Option<WindowDto>,
    #[serde(default)]
    weekly: Option<WindowDto>,
}

/// 只声明要读的字段；`api_key` / `user_email` / `subs_tier_name` 故意不在这里。
#[derive(Debug, Deserialize)]
struct AccountDto {
    is_subs_active: bool,
    #[serde(default)]
    subs_usage: Option<UsageDto>,
}

/// 解析 `POST /muse-code/key` 响应。
pub fn decode(body: &str) -> Result<Decoded, DecodeError> {
    let dto: AccountDto = serde_json::from_str(body).map_err(|_| invalid_json("Muse Code"))?;
    if !dto.is_subs_active {
        return Err(DecodeError::unavailable("当前账号没有 Muse Code 订阅"));
    }
    let usage = dto.subs_usage.as_ref();
    let session = window_limit(
        "muse-session",
        "5 小时",
        usage.and_then(|usage| usage.window.as_ref()),
        WindowKind::Session,
        DEFAULT_SESSION_SECS,
        true,
    );
    let weekly = window_limit(
        "muse-weekly",
        "每周",
        usage.and_then(|usage| usage.weekly.as_ref()),
        WindowKind::Weekly,
        WEEK_SECS,
        false,
    );
    Ok(Decoded::new(
        Balance::usd().with_limits(vec![session, weekly]),
    ))
}

fn window_limit(
    id: &str,
    title: &str,
    window: Option<&WindowDto>,
    kind: WindowKind,
    duration_secs: i64,
    use_reported_duration: bool,
) -> PercentLimit {
    let Some(window) = window else {
        // 套餐首次使用前 / 空闲窗口：Muse 没报就是已用 0%（remaining 100%）。
        return PercentLimit::new(id, title, Some(1.0));
    };
    let remaining = 1.0 - window.used_percent / 100.0;
    let resets_at_ms = window.resets_at.and_then(epoch_to_ms);
    let duration_secs = if use_reported_duration {
        window
            .window_duration_mins
            .filter(|mins| mins.is_finite() && *mins > 0.0)
            .map(|mins| (mins * 60.0).round() as i64)
            .filter(|secs| *secs > 0)
            .unwrap_or(duration_secs)
    } else {
        duration_secs
    };
    let quota_window = resets_at_ms.map(|ms| QuotaWindow::new(kind, duration_secs, ms));
    PercentLimit::new(id, title, Some(remaining))
        .with_resets(resets_at_ms)
        .with_window(quota_window)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SESSION_END: i64 = 1_793_800_800;
    const WEEKLY_RESET: i64 = 1_794_049_200;
    const SYNTHETIC_KEY: &str = "LLM|1234|SYNTHETIC-inference-key";

    fn body(subscribed: bool, usage: Option<&str>) -> String {
        let usage = usage
            .map(|usage| format!(r#","subs_usage":{usage}"#))
            .unwrap_or_default();
        format!(
            r#"{{"api_key":"{SYNTHETIC_KEY}","user_email":"muse@example.com","is_subs_active":{subscribed},"subs_tier_name":"Power Usage"{usage}}}"#,
        )
    }

    #[test]
    fn decodes_session_and_weekly_used_percent_into_remaining() {
        let usage = format!(
            r#"{{"window":{{"used_percent":42,"resets_at":{SESSION_END},"window_duration_mins":300}},"weekly":{{"used_percent":18,"resets_at":{WEEKLY_RESET}}}}}"#,
        );
        let decoded = decode(&body(true, Some(&usage))).unwrap();
        let session = decoded.balance.limit("muse-session").unwrap();
        assert!((session.remaining.unwrap() - 0.58).abs() < 1e-9);
        assert_eq!(session.resets_at_ms, Some(SESSION_END * 1_000));
        let window = session.window.as_ref().unwrap();
        assert_eq!(window.kind, WindowKind::Session);
        assert_eq!(window.duration_secs, 18_000);
        let weekly = decoded.balance.limit("muse-weekly").unwrap();
        assert!((weekly.remaining.unwrap() - 0.82).abs() < 1e-9);
        assert_eq!(weekly.window.as_ref().unwrap().kind, WindowKind::Weekly);
        assert_eq!(weekly.window.as_ref().unwrap().duration_secs, 604_800);
    }

    #[test]
    fn missing_usage_reads_zero_used_and_partial_usage_keeps_nothing_it_left_out() {
        let untouched = decode(&body(true, None)).unwrap();
        assert_eq!(
            untouched.balance.limit("muse-session").unwrap().remaining,
            Some(1.0)
        );
        assert_eq!(
            untouched.balance.limit("muse-weekly").unwrap().remaining,
            Some(1.0)
        );
        assert!(untouched
            .balance
            .limit("muse-session")
            .unwrap()
            .window
            .is_none());

        let weekly_only = decode(&body(true, Some(r#"{"weekly":{"used_percent":20}}"#))).unwrap();
        assert_eq!(
            weekly_only.balance.limit("muse-session").unwrap().remaining,
            Some(1.0)
        );
        assert_eq!(
            weekly_only.balance.limit("muse-weekly").unwrap().remaining,
            Some(0.8)
        );
        assert_eq!(
            weekly_only
                .balance
                .limit("muse-weekly")
                .unwrap()
                .resets_at_ms,
            None
        );
    }

    #[test]
    fn usage_over_the_limit_is_clamped_to_zero_remaining() {
        let usage = r#"{"weekly":{"used_percent":130.5,"resets_at":1794000000}}"#;
        let decoded = decode(&body(true, Some(usage))).unwrap();
        let weekly = decoded.balance.limit("muse-weekly").unwrap();
        assert_eq!(weekly.remaining, Some(0.0));
        assert_eq!(weekly.resets_at_ms, Some(1_794_000_000_000));
    }

    #[test]
    fn no_subscription_is_unavailable_and_malformed_is_invalid() {
        assert_eq!(
            decode(&body(false, None)).unwrap_err().kind_str(),
            "unavailable"
        );
        for raw in [
            "{}".to_string(),
            "not json".to_string(),
            r#"{"is_subs_active":"yes"}"#.to_string(),
            body(true, Some(r#"{"window":{"used_percent":"42"}}"#)),
            body(true, Some(r#"{"window":{"resets_at":1}}"#)),
        ] {
            assert_eq!(decode(&raw).unwrap_err().kind_str(), "invalid", "{raw}");
        }
    }

    #[test]
    fn decoded_model_never_carries_the_inference_key() {
        let usage = r#"{"weekly":{"used_percent":18}}"#;
        let decoded = decode(&body(true, Some(usage))).unwrap();
        let rendered = format!("{decoded:?}");
        assert!(!rendered.contains("SYNTHETIC-inference-key"));
        assert!(!rendered.contains("api_key"));
    }
}
