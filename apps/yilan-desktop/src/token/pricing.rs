//! 运行时定价快照：`<config_dir>/yilan/pricing.litellm.json` 24h 缓存，失败回落内嵌。
//!
//! 纯查表 / 合并规则在 `yilan-core::token::cost`；这里只做缓存读写、TTL 判定与一次 HTTP 拉取。

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use yilan_core::token::cost::{self, PriceTable};
use yilan_core::token::litellm;

/// 单次拉取超时（秒）：失败只回落内嵌，不阻塞交互太久。
pub const FETCH_TIMEOUT_SECS: u64 = 8;
/// 刷新进行中被重入调用时返回的固定文案。
const REFRESHING_ERROR: &str = "定价快照正在刷新，请稍候";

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

/// 拉取并校验一次远端快照（不写盘）：成功返回原始 JSON 与新表；失败返回中文原因。
fn fetch_pricing<T: FnOnce() -> Result<String, String>>(
    now_ms: i64,
    override_path: Option<&Path>,
    fetch: T,
) -> Result<(String, PriceTable), String> {
    let raw = fetch().map_err(|err| format!("联网刷新定价快照失败：{err}"))?;
    let table = PriceTable::load_layers(override_path, Some((&raw, now_ms)));
    if table.source() != "cache" {
        let reason = table.snapshot_error().unwrap_or("返回内容没有有效价目");
        return Err(format!("定价快照内容无效：{reason}"));
    }
    Ok((raw, table))
}

/// 手动立即刷新：强制拉取（忽略 TTL），校验后原子写缓存。
/// 网络 / 校验 / 写盘任一步失败都返回中文原因，旧缓存文件保持原样（不写半成品）。
pub fn refresh_pricing<T: FnOnce() -> Result<String, String>>(
    now_ms: i64,
    override_path: Option<&Path>,
    cache_path: Option<&Path>,
    fetch: T,
) -> Result<PriceTable, String> {
    let (raw, table) = fetch_pricing(now_ms, override_path, fetch)?;
    if let Some(path) = cache_path {
        write_cache(path, &raw).map_err(|err| format!("定价快照缓存写入失败：{err}"))?;
    }
    Ok(table)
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
    match fetch_pricing(now_ms, override_path, fetch) {
        Ok((raw, table)) => {
            if let Some(path) = cache_path {
                if let Err(err) = write_cache(path, &raw) {
                    eprintln!("yilan: 定价缓存写入失败 {}: {err}", path.display());
                }
            }
            table
        }
        Err(err) => {
            eprintln!("yilan: 定价快照刷新失败，回落内嵌：{err}");
            PriceTable::load(override_path)
        }
    }
}

/// `token_pricing_status` / `token_pricing_refresh` 的返回形状（camelCase，与设置页运行态一致）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenPricingStatus {
    /// 生效快照来源：`embedded`（内嵌）或 `cache`（联网缓存）。
    pub source: String,
    /// 生效快照的抓取时间（UTC epoch ms）；缺失 = null。
    pub updated_at: Option<i64>,
    /// 生效快照可定价的模型数（不含本机钉值与用户覆盖）。
    pub snapshot_models: usize,
    /// 内嵌快照抓取时间（UTC epoch ms）。
    pub embedded_captured_at: i64,
    /// 远端缓存文件路径；无配置目录时 null。
    pub cache_path: Option<String>,
    pub pinned_count: usize,
    pub override_count: usize,
    pub override_error: Option<String>,
    pub snapshot_error: Option<String>,
    /// 当前是否有刷新进行中。
    pub refreshing: bool,
    /// 最近一次手动刷新失败的中文原因；成功后清空。
    pub error: Option<String>,
}

impl TokenPricingStatus {
    pub fn from_table(
        table: &PriceTable,
        cache_path: Option<&Path>,
        refreshing: bool,
        error: Option<String>,
    ) -> Self {
        Self {
            source: table.source().to_string(),
            updated_at: table.last_updated_ms(),
            snapshot_models: table.snapshot_model_count(),
            embedded_captured_at: cost::EMBEDDED_SNAPSHOT_UPDATED_MS,
            cache_path: cache_path.map(|path| path.display().to_string()),
            pinned_count: table.pinned_count(),
            override_count: table.overridden().len(),
            override_error: table.override_error().map(str::to_string),
            snapshot_error: table.snapshot_error().map(str::to_string),
            refreshing,
            error,
        }
    }
}

/// 进程内定价表 + 刷新进行中标记：启动后台刷新与 `token_pricing_refresh` 共用。
pub struct PricingState {
    table: RwLock<PriceTable>,
    refreshing: AtomicBool,
    last_error: Mutex<Option<String>>,
}

impl PricingState {
    pub fn new(table: PriceTable) -> Self {
        Self {
            table: RwLock::new(table),
            refreshing: AtomicBool::new(false),
            last_error: Mutex::new(None),
        }
    }

    pub fn table(&self) -> PriceTable {
        self.table
            .read()
            .map(|slot| slot.clone())
            .unwrap_or_default()
    }

    pub fn status(&self, cache_path: Option<&Path>) -> TokenPricingStatus {
        let error = self.last_error.lock().ok().and_then(|slot| slot.clone());
        let refreshing = self.refreshing.load(Ordering::SeqCst);
        match self.table.read() {
            Ok(table) => TokenPricingStatus::from_table(&table, cache_path, refreshing, error),
            Err(_) => TokenPricingStatus::from_table(
                &PriceTable::default(),
                cache_path,
                refreshing,
                error,
            ),
        }
    }

    /// 立即强制刷新（忽略 TTL）：成功替换内存表；失败保留旧表与旧缓存并把错误写进 status.error。
    /// 返回 `(status, changed)`，`changed` 用于决定是否 emit `yilan://token-updated`。
    pub fn refresh_now<T: FnOnce() -> Result<String, String>>(
        &self,
        now_ms: i64,
        override_path: Option<&Path>,
        cache_path: Option<&Path>,
        fetch: T,
    ) -> (TokenPricingStatus, bool) {
        if !self.begin() {
            let mut status = self.status(cache_path);
            status.error = Some(REFRESHING_ERROR.to_string());
            return (status, false);
        }
        let changed = match refresh_pricing(now_ms, override_path, cache_path, fetch) {
            Ok(table) => {
                let changed = self.replace(table);
                self.set_last_error(None);
                changed
            }
            Err(err) => {
                self.set_last_error(Some(err));
                false
            }
        };
        self.end();
        (self.status(cache_path), changed)
    }

    /// 启动时的后台刷新：新鲜缓存直接用；过期才联网，失败回落内嵌（sys-price 既有契约）。
    pub fn refresh_if_stale<T: FnOnce() -> Result<String, String>>(
        &self,
        now_ms: i64,
        override_path: Option<&Path>,
        cache_path: Option<&Path>,
        fetch: T,
    ) -> bool {
        if !self.begin() {
            return false;
        }
        let table = load_pricing(now_ms, override_path, cache_path, false, fetch);
        let changed = self.replace(table);
        if changed {
            self.set_last_error(None);
        }
        self.end();
        changed
    }

    fn begin(&self) -> bool {
        self.refreshing
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
    }

    fn end(&self) {
        self.refreshing.store(false, Ordering::SeqCst);
    }

    fn replace(&self, table: PriceTable) -> bool {
        match self.table.write() {
            Ok(mut slot) => {
                let changed = *slot != table;
                *slot = table;
                changed
            }
            Err(_) => false,
        }
    }

    fn set_last_error(&self, error: Option<String>) {
        if let Ok(mut slot) = self.last_error.lock() {
            *slot = error;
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
    if let Err(err) = std::fs::write(&tmp, raw) {
        let _ = std::fs::remove_file(&tmp);
        return Err(err.to_string());
    }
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

    fn embedded_state() -> PricingState {
        PricingState::new(PriceTable::embedded())
    }

    #[test]
    fn status_maps_table_metadata_in_camel_case_contract() {
        let path = Path::new("/tmp/yilan/pricing.litellm.json");
        let status = embedded_state().status(Some(path));
        assert_eq!(status.source, "embedded");
        assert_eq!(status.updated_at, Some(cost::EMBEDDED_SNAPSHOT_UPDATED_MS));
        assert_eq!(
            status.embedded_captured_at,
            cost::EMBEDDED_SNAPSHOT_UPDATED_MS
        );
        assert!(status.snapshot_models >= 5000);
        assert_eq!(status.pinned_count, 6);
        assert_eq!(status.override_count, 0);
        assert_eq!(
            status.cache_path.as_deref(),
            Some("/tmp/yilan/pricing.litellm.json")
        );
        assert!(!status.refreshing);
        assert_eq!(status.error, None);
        let value = serde_json::to_value(&status).unwrap();
        for key in [
            "updatedAt",
            "snapshotModels",
            "embeddedCapturedAt",
            "cachePath",
            "pinnedCount",
            "overrideCount",
        ] {
            assert!(value.get(key).is_some(), "缺字段 {key}");
        }
        assert!(value.get("updated_at").is_none());
    }

    #[test]
    fn status_reports_override_count_and_override_error() {
        let dir = temp_dir("override-status");
        let override_file = dir.join("token-pricing.json");
        std::fs::write(
            &override_file,
            r#"{"models":{"gpt-5":{"input":9.0,"output":10.0}}}"#,
        )
        .unwrap();
        let status = PricingState::new(PriceTable::load(Some(&override_file))).status(None);
        assert_eq!(status.override_count, 1);
        assert_eq!(status.override_error, None);
        assert_eq!(status.cache_path, None);
        std::fs::write(&override_file, "{broken").unwrap();
        let broken = PricingState::new(PriceTable::load(Some(&override_file))).status(None);
        assert_eq!(broken.override_count, 0);
        assert!(broken
            .override_error
            .unwrap_or_default()
            .contains("token-pricing.json"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn manual_refresh_ignores_fresh_cache_and_applies_written_snapshot() {
        let dir = temp_dir("manual");
        let cache = dir.join("pricing.litellm.json");
        std::fs::write(&cache, snapshot("2e-6")).unwrap();
        // 刚写的缓存是新鲜的：后台路径不会拉取，手动刷新仍必须强制拉取。
        let now = file_mtime_ms(&cache).unwrap() + 1_000;
        let state = PricingState::new(load_cached(now, None, Some(&cache)));
        assert_eq!(state.table().source(), "cache");
        close(state.table().price("gpt-5").unwrap().input, 2.0);
        let (status, changed) = state.refresh_now(now, None, Some(&cache), || Ok(snapshot("3e-6")));
        assert!(changed);
        assert_eq!(status.source, "cache");
        assert_eq!(status.updated_at, Some(now));
        assert_eq!(status.snapshot_models, 1);
        assert_eq!(status.error, None);
        assert!(!status.refreshing);
        close(state.table().price("gpt-5").unwrap().input, 3.0);
        assert!(std::fs::read_to_string(&cache).unwrap().contains("3e-6"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn manual_refresh_failure_keeps_existing_cache_table_and_reports_chinese_error() {
        let dir = temp_dir("manual-fail");
        let cache = dir.join("pricing.litellm.json");
        let old_raw = snapshot("2e-6");
        std::fs::write(&cache, &old_raw).unwrap();
        let old_updated = file_mtime_ms(&cache).unwrap();
        let now = old_updated + 1_000;
        let state = PricingState::new(load_cached(now, None, Some(&cache)));
        let (status, changed) =
            state.refresh_now(now, None, Some(&cache), || Err("network down".to_string()));
        assert!(!changed);
        assert_eq!(status.source, "cache");
        assert_eq!(status.updated_at, Some(old_updated));
        assert_eq!(status.snapshot_models, 1);
        let error = status.error.clone().expect("失败要返回中文原因");
        assert!(error.contains("联网刷新定价快照失败"), "{error}");
        assert!(error.contains("network down"), "{error}");
        close(state.table().price("gpt-5").unwrap().input, 2.0);
        assert_eq!(
            std::fs::read_to_string(&cache).unwrap(),
            old_raw,
            "失败不改旧缓存"
        );
        // 旧表与错误都保留在只读状态里
        let read = state.status(Some(&cache));
        assert_eq!(read.source, "cache");
        assert_eq!(read.error, status.error);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn manual_refresh_invalid_snapshot_keeps_old_cache() {
        let dir = temp_dir("manual-invalid");
        let cache = dir.join("pricing.litellm.json");
        let old_raw = snapshot("2e-6");
        std::fs::write(&cache, &old_raw).unwrap();
        let now = file_mtime_ms(&cache).unwrap() + 1_000;
        let state = PricingState::new(load_cached(now, None, Some(&cache)));
        let (status, changed) =
            state.refresh_now(now, None, Some(&cache), || Ok("not json".to_string()));
        assert!(!changed);
        let error = status.error.clone().expect("无效快照要报错");
        assert!(error.contains("定价快照内容无效"), "{error}");
        assert_eq!(status.source, "cache");
        assert_eq!(std::fs::read_to_string(&cache).unwrap(), old_raw);
        close(state.table().price("gpt-5").unwrap().input, 2.0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn manual_refresh_is_not_reentrant_while_refreshing() {
        let dir = temp_dir("manual-reentry");
        let cache = dir.join("pricing.litellm.json");
        let state = embedded_state();
        let now = 1_800_000_000_000i64;
        let mut inner_error = String::new();
        let (status, changed) = state.refresh_now(now, None, Some(&cache), || {
            let (inner, inner_changed) =
                state.refresh_now(now, None, Some(&cache), || panic!("刷新中不得再次联网"));
            assert!(!inner_changed);
            assert!(inner.refreshing, "重入返回的仍是进行中状态");
            inner_error = inner.error.unwrap_or_default();
            // 启动后台路径共用同一把锁：手动刷新进行中也不得另起一次拉取
            let stale = state.refresh_if_stale(now, None, Some(&cache), || {
                panic!("后台不应在手动刷新中联网")
            });
            assert!(!stale);
            Ok(snapshot("3e-6"))
        });
        assert!(changed);
        assert_eq!(status.error, None);
        assert_eq!(inner_error, "定价快照正在刷新，请稍候");
        // 结束后锁已释放，可再次刷新
        let (again, changed) =
            state.refresh_now(now + 1, None, Some(&cache), || Ok(snapshot("4e-6")));
        assert!(changed);
        assert_eq!(again.error, None);
        close(state.table().price("gpt-5").unwrap().input, 4.0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn manual_refresh_write_failure_keeps_old_table_and_cleans_temp_file() {
        let dir = temp_dir("manual-write");
        let cache = dir.join("pricing.litellm.json");
        // 目标路径是目录 → rename 失败；旧表不得被替换，临时文件要清理。
        std::fs::create_dir_all(&cache).unwrap();
        let state = embedded_state();
        let old = state.table();
        let now = 1_800_000_000_000i64;
        let (status, changed) = state.refresh_now(now, None, Some(&cache), || Ok(snapshot("3e-6")));
        assert!(!changed);
        let error = status.error.clone().expect("写盘失败要报错");
        assert!(error.contains("定价快照缓存写入失败"), "{error}");
        assert_eq!(status.source, "embedded");
        assert_eq!(state.table(), old, "写盘失败不应用新表");
        let leftovers: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .filter(|name| name.contains(".tmp-"))
            .collect();
        assert!(leftovers.is_empty(), "残留临时文件：{leftovers:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
