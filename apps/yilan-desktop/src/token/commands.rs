//! Tauri 命令：失败降级为空快照 / 状态，不 panic、不抛字符串错误。

use std::sync::Arc;

use tauri::State;
use yilan_core::token::{TokenDetail, TokenSnapshot, TokenStatus};

use super::pricing::TokenPricingStatus;
use super::TokenState;

#[tauri::command]
pub fn token_status(state: State<'_, Arc<TokenState>>) -> TokenStatus {
    state.status()
}

/// `dimension` 为契约之外的**可选**扩展（默认 project）；旧前端只传 range 也能用。
#[tauri::command]
pub fn token_snapshot(
    range: Option<String>,
    dimension: Option<String>,
    source: Option<String>,
    state: State<'_, Arc<TokenState>>,
) -> TokenSnapshot {
    state.snapshot(range.as_deref(), dimension.as_deref(), source.as_deref())
}

/// `bucket` 为单桶起始 epoch ms；兼容数字与数字字符串。
#[tauri::command]
pub fn token_detail(
    kind: Option<String>,
    range: Option<String>,
    bucket: Option<serde_json::Value>,
    source: Option<String>,
    state: State<'_, Arc<TokenState>>,
) -> TokenDetail {
    state.detail(
        kind.as_deref(),
        range.as_deref(),
        bucket_start(bucket),
        source.as_deref(),
    )
}

#[tauri::command]
pub fn token_refresh(state: State<'_, Arc<TokenState>>) -> TokenStatus {
    state.request(super::IndexRequest::Refresh)
}

#[tauri::command]
pub fn token_rebuild(state: State<'_, Arc<TokenState>>) -> TokenStatus {
    state.request(super::IndexRequest::Rebuild)
}

/// 只读：当前生效的定价快照来源 / 时间 / 模型数 / 钉值与覆盖统计；不发网络。
#[tauri::command]
pub fn token_pricing_status(state: State<'_, Arc<TokenState>>) -> TokenPricingStatus {
    state.pricing_status()
}

/// 立即强制联网刷新 LiteLLM 快照（忽略 24h TTL）；阻塞拉取放到 `spawn_blocking`。
/// 网络 / 校验 / 写盘失败保留旧表与旧缓存，中文原因在 `status.error` 里；仅任务 join 失败返回 Err。
#[tauri::command]
pub async fn token_pricing_refresh(
    state: State<'_, Arc<TokenState>>,
) -> Result<TokenPricingStatus, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || state.refresh_pricing())
        .await
        .map_err(|error| format!("刷新定价快照任务失败：{error}"))
}

fn bucket_start(value: Option<serde_json::Value>) -> Option<i64> {
    match value? {
        serde_json::Value::Number(number) => number.as_i64(),
        serde_json::Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::bucket_start;

    #[test]
    fn bucket_accepts_number_and_numeric_string() {
        assert_eq!(
            bucket_start(Some(serde_json::json!(1_797_163_738_000i64))),
            Some(1_797_163_738_000)
        );
        assert_eq!(
            bucket_start(Some(serde_json::json!("1797163738000"))),
            Some(1_797_163_738_000)
        );
        assert_eq!(bucket_start(Some(serde_json::json!("abc"))), None);
        assert_eq!(bucket_start(None), None);
    }
}
