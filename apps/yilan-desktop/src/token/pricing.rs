//! 运行时定价快照：`<config_dir>/yilan/pricing.litellm.json` 24h 缓存，失败回落内嵌。
//!
//! 纯查表 / 合并规则在 `yilan-core::token::cost`；这里只做缓存读写、TTL 判定与一次 HTTP 拉取。

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use yilan_core::token::cost::{self, PriceTable};
use yilan_core::token::litellm;

/// 单次拉取超时（秒）：失败只回落内嵌，不阻塞交互太久。
pub const FETCH_TIMEOUT_SECS: u64 = 8;

/// 覆盖表路径：与 settings.json 同目录（`<config_dir>/yilan/token-pricing.json`）。
pub fn override_path() -> Option<PathBuf> {
    yilan_platform::paths::settings_path()?
        .parent()
        .map(|dir| dir.join(cost::OVERRIDE_FILE))
}

/// 远端快照缓存路径：`<config_dir>/yilan/pricing.litellm.json`。
pub fn cache_path() -> Option<PathBuf> {
    yilan_platform::paths::settings_path()?
        .parent()
        .map(|dir| dir.join(cost::SNAPSHOT_FILE))
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

/// 只看「新鲜缓存或内嵌」，不发网络请求（GUI 启动初值 / 离线路径）。
pub fn load_cached(
    now_ms: i64,
    override_path: Option<&Path>,
    cache_path: Option<&Path>,
) -> PriceTable {
    if let Some(table) = fresh_cache(now_ms, override_path, cache_path) {
        return table;
    }
    PriceTable::load(override_path)
}

/// 定价表加载：offline → 内嵌快照（+ 覆盖）；否则新鲜缓存直接用，过期 / 缺失才调用 `fetch`。
///
/// `fetch` 成功但解析失败 → 不写缓存、回落内嵌；`fetch` 失败 → 回落内嵌，不返回错误。
pub fn load_pricing<T: FnOnce() -> Result<String, String>>(
    now_ms: i64,
    override_path: Option<&Path>,
    cache_path: Option<&Path>,
    offline: bool,
    fetch: T,
) -> PriceTable {
    if offline {
        return PriceTable::load(override_path);
    }
    if let Some(table) = fresh_cache(now_ms, override_path, cache_path) {
        return table;
    }
    match fetch() {
        Ok(raw) => {
            let table = PriceTable::load_layers(override_path, Some((&raw, now_ms)));
            if table.source() == "cache" {
                if let Some(path) = cache_path {
                    if let Err(err) = write_cache(path, &raw) {
                        eprintln!("yilan: 定价缓存写入失败 {}: {err}", path.display());
                    }
                }
                table
            } else {
                eprintln!(
                    "yilan: 定价快照刷新无效，回落内嵌：{}",
                    table.snapshot_error().unwrap_or("未知原因")
                );
                PriceTable::load(override_path)
            }
        }
        Err(err) => {
            eprintln!("yilan: 定价快照刷新失败，回落内嵌：{err}");
            PriceTable::load(override_path)
        }
    }
}

fn fresh_cache(
    now_ms: i64,
    override_path: Option<&Path>,
    cache_path: Option<&Path>,
) -> Option<PriceTable> {
    let path = cache_path?;
    let raw = std::fs::read_to_string(path).ok()?;
    let updated_ms = file_mtime_ms(path)?;
    if now_ms.saturating_sub(updated_ms) >= cost::SNAPSHOT_TTL_MS {
        return None;
    }
    let table = PriceTable::load_layers(override_path, Some((&raw, updated_ms)));
    (table.source() == "cache").then_some(table)
}

fn file_mtime_ms(path: &Path) -> Option<i64> {
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;
    modified
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|duration| duration.as_millis() as i64)
}

fn write_cache(path: &Path, raw: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|err| err.to_string())?;
    }
    let tmp = path.with_extension(format!("json.tmp-{}", std::process::id()));
    std::fs::write(&tmp, raw).map_err(|err| err.to_string())?;
    std::fs::rename(&tmp, path).map_err(|err| {
        let _ = std::fs::remove_file(&tmp);
        err.to_string()
    })
}

/// 用既有 billing HTTP 客户端拉取 LiteLLM 快照（rustls + 代理探测 + 超时）。
pub fn fetch_snapshot() -> Result<String, String> {
    let request = yilan_billing::http::HttpRequest::get(litellm::SNAPSHOT_URL)
        .with_timeout_secs(FETCH_TIMEOUT_SECS);
    let client = yilan_billing::http::Client::new().map_err(|err| err.to_string())?;
    tauri::async_runtime::block_on(async {
        client.get(&request).await.map_err(|err| err.to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|value| value.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("yilan-pricing-sync-{tag}-{nanos}"));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn snapshot(input_per_token: &str) -> String {
        format!(
            r#"{{"gpt-5":{{"input_cost_per_token":{input_per_token},"output_cost_per_token":1e-5,"litellm_provider":"openai"}}}}"#
        )
    }

    fn close(left: f64, right: f64) {
        assert!((left - right).abs() < 1e-9, "{left} != {right}");
    }

    #[test]
    fn fresh_cache_skips_fetch_and_uses_cache() {
        let dir = temp_dir("fresh");
        let cache = dir.join("pricing.litellm.json");
        std::fs::write(&cache, snapshot("2e-6")).unwrap();
        let table = load_pricing(now_ms(), None, Some(&cache), false, || {
            panic!("新鲜缓存不应触发拉取")
        });
        assert_eq!(table.source(), "cache");
        close(table.price("gpt-5").unwrap().input, 2.0);
        assert!(table.last_updated_ms().is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stale_cache_refreshes_and_rewrites_cache() {
        let dir = temp_dir("stale");
        let cache = dir.join("pricing.litellm.json");
        std::fs::write(&cache, snapshot("2e-6")).unwrap();
        let stale_now = file_mtime_ms(&cache).unwrap() + cost::SNAPSHOT_TTL_MS + 1_000;
        let mut calls = 0;
        let table = load_pricing(stale_now, None, Some(&cache), false, || {
            calls += 1;
            Ok(snapshot("3e-6"))
        });
        assert_eq!(calls, 1);
        assert_eq!(table.source(), "cache");
        close(table.price("gpt-5").unwrap().input, 3.0);
        let written = std::fs::read_to_string(&cache).unwrap();
        assert!(written.contains("3e-6"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn offline_forces_embedded_and_skips_cache_and_fetch() {
        let dir = temp_dir("offline");
        let cache = dir.join("pricing.litellm.json");
        std::fs::write(&cache, snapshot("2e-6")).unwrap();
        let table = load_pricing(now_ms(), None, Some(&cache), true, || {
            panic!("offline 不应触发拉取")
        });
        assert_eq!(table.source(), "embedded");
        close(table.price("gpt-5").unwrap().input, 1.25);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn fetch_failure_falls_back_to_embedded_without_error() {
        let dir = temp_dir("fail");
        let cache = dir.join("pricing.litellm.json");
        let table = load_pricing(now_ms(), None, Some(&cache), false, || {
            Err("network down".to_string())
        });
        assert_eq!(table.source(), "embedded");
        close(table.price("gpt-5").unwrap().input, 1.25);
        assert!(!cache.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn invalid_fetched_snapshot_is_not_cached_and_falls_back() {
        let dir = temp_dir("invalid");
        let cache = dir.join("pricing.litellm.json");
        let table = load_pricing(now_ms(), None, Some(&cache), false, || {
            Ok("not json".to_string())
        });
        assert_eq!(table.source(), "embedded");
        close(table.price("gpt-5").unwrap().input, 1.25);
        assert!(!cache.exists());
        // 损坏缓存同样回落内嵌
        std::fs::write(&cache, "{broken").unwrap();
        let cached = load_cached(now_ms(), None, Some(&cache));
        assert_eq!(cached.source(), "embedded");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn override_still_applies_after_cache_load_and_fallback() {
        let dir = temp_dir("override");
        let cache = dir.join("pricing.litellm.json");
        let override_file = dir.join("token-pricing.json");
        std::fs::write(&cache, snapshot("2e-6")).unwrap();
        std::fs::write(
            &override_file,
            r#"{"models":{"gpt-5":{"input":9.0,"output":10.0}}}"#,
        )
        .unwrap();
        let cached = load_pricing(now_ms(), Some(&override_file), Some(&cache), false, || {
            panic!("fresh cache")
        });
        close(cached.price("gpt-5").unwrap().input, 9.0);
        let embedded = load_pricing(now_ms(), Some(&override_file), Some(&cache), true, || {
            panic!("offline")
        });
        close(embedded.price("gpt-5").unwrap().input, 9.0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
