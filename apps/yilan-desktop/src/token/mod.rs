//! Token 用量后台索引：扫描 `~/.dsh/sessions`、增量入库、推送 `TokenStatus`。
//!
//! 职责边界：本模块只做编排（线程 / 事件 / 缓存）；解析与口径全部在
//! `yilan-token` 与 `yilan-core::token`，SQLite 在 `yilan-store`。

pub mod commands;
pub mod index;
pub mod pricing;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant, SystemTime};

use tauri::{AppHandle, Emitter, Listener, Manager};
use yilan_core::menubar::MenubarToken;
use yilan_core::settings2::SettingsV2;
#[cfg(test)]
use yilan_core::token::cost::PriceTable;
use yilan_core::token::windows::{detail_load_start_ms, snapshot_load_start_ms};
use yilan_core::token::{
    source_of, DetailKind, TokenDetail, TokenDimension, TokenEvent, TokenRange, TokenSnapshot,
    TokenSource, TokenStatus,
};
use yilan_store::Store;
use yilan_token::{scan_sources_chunk, SourceRoots};

use crate::settings::commands::SETTINGS_CHANGED_EVENT;
use crate::settings::SettingsStore;

pub const TOKEN_EVENT: &str = "yilan://token-updated";

/// 菜单栏 Token 三项的聚合缓存：每 tick 读取，≥10s 才重新聚合事件。
const MENUBAR_TOKEN_TTL: Duration = Duration::from_secs(10);

#[derive(Clone, Copy)]
struct MenubarTokenCache {
    at: Instant,
    token: Option<MenubarToken>,
}

#[derive(Clone, Copy, Debug)]
pub enum IndexRequest {
    Refresh,
    Rebuild,
    /// 设置变更唤醒：重读设置，按需（roots 变化 / 定时器到期）扫描，不 busy loop。
    SettingsChanged,
}

/// 一次扫描使用的配置快照：`enabled`/`interval_ms` 来自 core 归一后的设置。
struct ScanConfig {
    enabled: bool,
    interval_ms: i64,
    roots: SourceRoots,
}

/// 一次按需加载的事件窗口；`since_ms` 是 SQLite 查询起点。
struct LoadedEvents {
    since_ms: i64,
    events: Arc<Vec<TokenEvent>>,
}

pub struct TokenState {
    app: AppHandle,
    store: Option<Arc<Store>>,
    /// 启动时由 HOME / XDG 派生的默认根（设置覆写在每次扫描前应用）。
    base_roots: SourceRoots,
    /// 与设置页同一份进程内设置；拿不到时按默认设置（四类来源开、autoIndex 开/60s，取既有行为）。
    settings: Option<Arc<SettingsStore>>,
    status: Mutex<TokenStatus>,
    /// 按需加载的事件窗口：`None` = 尚未请求过 Token 数据（启动不再常驻 60 天全量）。
    events: RwLock<Option<LoadedEvents>>,
    /// 菜单栏 Token 三项缓存：索引状态变化（set_status / invalidate / reload）时失效。
    menubar_cache: Mutex<Option<MenubarTokenCache>>,
    /// 定价表：内嵌 / 远端缓存快照 + 本地覆盖；后台刷新成功后替换并发事件。
    pricing: pricing::PricingState,
    request: Sender<IndexRequest>,
    rebuild: AtomicBool,
}

impl TokenState {
    /// 当前生效的来源根（启用过滤 + rootPath / harness 覆写）；设置总览与索引线程共用。
    pub fn effective_roots(&self) -> SourceRoots {
        let settings = self
            .settings
            .as_ref()
            .map(|store| store.current())
            .unwrap_or_default();
        index::effective_roots(self.base_roots.clone(), &settings)
    }

    fn scan_config(&self) -> ScanConfig {
        let settings = self
            .settings
            .as_ref()
            .map(|store| store.current())
            .unwrap_or_default();
        ScanConfig {
            enabled: settings.token.auto_index.enabled,
            interval_ms: settings.token.auto_index.interval,
            roots: index::effective_roots(self.base_roots.clone(), &settings),
        }
    }

    pub fn status(&self) -> TokenStatus {
        self.status
            .lock()
            .map(|slot| slot.clone())
            .unwrap_or_default()
    }

    fn set_status(&self, next: TokenStatus) {
        let changed = match self.status.lock() {
            Ok(mut slot) => {
                let changed = *slot != next;
                *slot = next;
                changed
            }
            Err(_) => false,
        };
        if changed {
            self.invalidate_menubar_cache();
        }
    }

    fn invalidate_menubar_cache(&self) {
        if let Ok(mut slot) = self.menubar_cache.lock() {
            *slot = None;
        }
    }

    /// 菜单栏 Token 三项：带缓存（≤1 次/10s，索引状态变化时失效）；尚未就绪返回 `None`（渲染 `—`）。
    pub fn menubar_token(&self) -> Option<MenubarToken> {
        if let Ok(slot) = self.menubar_cache.lock() {
            if let Some(cached) = slot.as_ref() {
                if cached.at.elapsed() < MENUBAR_TOKEN_TTL {
                    return cached.token;
                }
            }
        }
        let token = self.load_menubar_token();
        if let Ok(mut slot) = self.menubar_cache.lock() {
            *slot = Some(MenubarTokenCache {
                at: Instant::now(),
                token,
            });
        }
        token
    }

    fn load_menubar_token(&self) -> Option<MenubarToken> {
        let status = self.status();
        // 首扫完成前不把空库报成 0；数据源不可用 / 无存储同样视为未取到。
        if !status.available || status.last_scan_ms.is_none() || self.store.is_none() {
            return None;
        }
        // 读库失败不能退化成“空事件 = 0 tokens”：按未取到（None → —）处理。
        let now = now_ms();
        let today = self
            .snapshot_for_window(TokenRange::Today, None, None, now)
            .ok()?;
        let week = self
            .snapshot_for_window(TokenRange::Days7, None, None, now)
            .ok()?;
        Some(menubar_token_from(&today, &week))
    }

    fn emit(&self) {
        let _ = self.app.emit(TOKEN_EVENT, self.status());
    }

    /// 取覆盖 `since_ms` 起的事件；缓存已覆盖时直接复用，否则按需从 SQLite 重载该窗口。
    /// 窗口由调用方按 range 算最小起点（`snapshot_load_start_ms` / `detail_load_start_ms`）。
    fn events_for(&self, since_ms: i64) -> Result<Arc<Vec<TokenEvent>>, String> {
        if let Ok(slot) = self.events.read() {
            if let Some(cached) = slot.as_ref() {
                if cached.since_ms <= since_ms {
                    return Ok(Arc::clone(&cached.events));
                }
            }
        }
        let Some(store) = self.store.as_deref() else {
            return Ok(Arc::new(Vec::new()));
        };
        match store.token_events_since(since_ms) {
            Ok(events) => {
                let events = Arc::new(events);
                if let Ok(mut slot) = self.events.write() {
                    *slot = Some(LoadedEvents {
                        since_ms,
                        events: Arc::clone(&events),
                    });
                }
                Ok(events)
            }
            Err(err) => Err(err.to_string()),
        }
    }

    /// 读取指定窗口的聚合结果；事件读取失败返回 Err（调用方决定降级方式）。
    fn snapshot_for_window(
        &self,
        range_value: TokenRange,
        dimension: Option<&str>,
        source: Option<&str>,
        now: i64,
    ) -> Result<TokenSnapshot, String> {
        let events = self.events_for(snapshot_load_start_ms(range_value, now))?;
        let pricing = self.pricing.table();
        // 显式传定价表：让「覆盖表 / 快照缓存」在面板里真的生效（不依赖进程内全局表）。
        Ok(yilan_core::token::aggregate::snapshot_with_source(
            range_value,
            TokenDimension::parse(dimension),
            now,
            &events,
            &pricing,
            TokenSource::parse_filter(source),
        ))
    }

    pub fn snapshot(
        &self,
        range: Option<&str>,
        dimension: Option<&str>,
        source: Option<&str>,
    ) -> TokenSnapshot {
        let range_value = TokenRange::parse(range.unwrap_or("today"));
        let now = now_ms();
        self.snapshot_for_window(range_value, dimension, source, now)
            .unwrap_or_else(|err| {
                eprintln!("yilan: token 读取事件失败 {err}");
                let pricing = self.pricing.table();
                yilan_core::token::aggregate::snapshot_with_source(
                    range_value,
                    TokenDimension::parse(dimension),
                    now,
                    &[],
                    &pricing,
                    TokenSource::parse_filter(source),
                )
            })
    }

    pub fn detail(
        &self,
        kind: Option<&str>,
        range: Option<&str>,
        bucket: Option<i64>,
        source: Option<&str>,
    ) -> TokenDetail {
        let detail_kind = DetailKind::parse(kind);
        let range_value = TokenRange::parse(range.unwrap_or("today"));
        let now = now_ms();
        let events = self
            .events_for(detail_load_start_ms(
                detail_kind == DetailKind::Trend,
                range_value,
                now,
            ))
            .unwrap_or_else(|err| {
                eprintln!("yilan: token 读取事件失败 {err}");
                Arc::new(Vec::new())
            });
        // 二级页与主屏共用同一来源筛选；"all" / 未知值 = 不过滤。
        let filtered: Vec<TokenEvent> = match TokenSource::parse_filter(source) {
            Some(wanted) => events
                .iter()
                .filter(|event| source_of(event) == wanted)
                .cloned()
                .collect(),
            None => (*events).clone(),
        };
        yilan_core::token::detail(detail_kind, range_value, now, &filtered, bucket)
    }

    /// 请求立即重扫；返回「已进入索引」的状态，真实进度由事件推进。
    pub fn request(&self, request: IndexRequest) -> TokenStatus {
        if matches!(request, IndexRequest::Rebuild) {
            self.rebuild.store(true, Ordering::SeqCst);
        }
        let _ = self.request.send(request);
        let mut status = self.status();
        if status.available {
            status.indexing = true;
            status.indexed_files = 0;
            self.set_status(status.clone());
            self.emit();
        }
        status
    }

    /// 当前生效定价快照的状态（只读，不发网络）。
    pub fn pricing_status(&self) -> pricing::TokenPricingStatus {
        self.pricing.status(pricing::cache_path().as_deref())
    }

    /// 立即强制联网刷新定价快照（阻塞，Tauri 命令里放 `spawn_blocking`）。
    /// 失败保留旧表与旧缓存，中文原因在返回的 `error` 里。
    pub fn refresh_pricing(&self) -> pricing::TokenPricingStatus {
        let override_path = pricing::override_path();
        let cache_path = pricing::cache_path();
        let (status, changed) = self.pricing.refresh_now(
            pricing::now_ms(),
            override_path.as_deref(),
            cache_path.as_deref(),
            pricing::fetch_snapshot,
        );
        if changed {
            self.emit();
        }
        status
    }

    /// 启动 / 定时后台刷新：新鲜缓存直接用，过期才联网，失败回落内嵌。
    fn refresh_pricing_if_stale(&self) -> bool {
        let override_path = pricing::override_path();
        let cache_path = pricing::cache_path();
        self.pricing.refresh_if_stale(
            pricing::now_ms(),
            override_path.as_deref(),
            cache_path.as_deref(),
            pricing::fetch_snapshot,
        )
    }
}

/// 注册状态并启动后台索引线程。
pub fn init(app: &AppHandle, store: Option<Arc<Store>>) -> Arc<TokenState> {
    let base_roots = index::roots_from_env();
    let settings = app
        .try_state::<Arc<SettingsStore>>()
        .map(|state| state.inner().clone());
    let effective = settings
        .as_ref()
        .map(|store| index::effective_roots(base_roots.clone(), &store.current()))
        .unwrap_or_else(|| index::effective_roots(base_roots.clone(), &SettingsV2::default()));
    let (sender, receiver) = mpsc::channel();
    let initial = initial_status(&effective, store.is_some());
    let state = Arc::new(TokenState {
        app: app.clone(),
        store,
        base_roots,
        settings,
        status: Mutex::new(initial),
        events: RwLock::new(None),
        menubar_cache: Mutex::new(None),
        pricing: pricing::PricingState::new(pricing::load_cached(
            pricing::now_ms(),
            pricing::override_path().as_deref(),
            pricing::cache_path().as_deref(),
        )),
        request: sender,
        rebuild: AtomicBool::new(false),
    });
    app.manage(Arc::clone(&state));
    spawn_pricing_refresh(Arc::clone(&state));
    // 任何设置写入都会 emit settings:changed；索引线程只被唤醒重读，不立即盲扫。
    let wake = state.request.clone();
    app.listen(SETTINGS_CHANGED_EVENT, move |_event| {
        let _ = wake.send(IndexRequest::SettingsChanged);
    });
    spawn_indexer(Arc::clone(&state), receiver);
    state
}

/// 定时等待：autoIndex 关闭 → 阻塞等唤醒（None，不周期重扫）；开启 → 距上次扫描满 interval 再扫。
fn wait_timeout(enabled: bool, interval_ms: i64, elapsed: Duration) -> Option<Duration> {
    if !enabled {
        return None;
    }
    let interval = Duration::from_millis(interval_ms.max(1) as u64);
    Some(interval.saturating_sub(elapsed))
}

fn spawn_indexer(state: Arc<TokenState>, receiver: Receiver<IndexRequest>) {
    std::thread::spawn(move || {
        // 启动时保留一次初始扫描（既有行为）；之后 autoIndex=false 不再周期重扫。
        let mut pending_scan = true;
        let mut pending_rebuild = false;
        let mut last_roots: Option<SourceRoots> = None;
        let mut last_scan_at: Option<Instant> = None;
        loop {
            let config = state.scan_config();
            if last_roots.as_ref() != Some(&config.roots) {
                // 来源启用 / rootPath / harness 变更：即时重扫一次（即使 autoIndex 关）。
                pending_scan = true;
            }
            if pending_scan {
                let rebuild = state.rebuild.swap(false, Ordering::SeqCst) || pending_rebuild;
                pending_rebuild = false;
                scan_once(&state, rebuild, &config.roots);
                last_roots = Some(config.roots.clone());
                last_scan_at = Some(Instant::now());
                pending_scan = false;
                // 扫描期间设置可能又变了：回顶部重读。
                continue;
            }
            let elapsed = last_scan_at.map(|at| at.elapsed()).unwrap_or_default();
            let received = match wait_timeout(config.enabled, config.interval_ms, elapsed) {
                Some(timeout) => match receiver.recv_timeout(timeout) {
                    Ok(request) => Some(request),
                    Err(RecvTimeoutError::Timeout) => {
                        pending_scan = true;
                        None
                    }
                    Err(RecvTimeoutError::Disconnected) => return,
                },
                None => match receiver.recv() {
                    Ok(request) => Some(request),
                    Err(_) => return,
                },
            };
            match received {
                Some(IndexRequest::Refresh) => pending_scan = true,
                Some(IndexRequest::Rebuild) => {
                    pending_rebuild = true;
                    pending_scan = true;
                }
                Some(IndexRequest::SettingsChanged) | None => {}
            }
        }
    });
}

fn scan_once(state: &TokenState, rebuild: bool, roots: &SourceRoots) {
    let Some(store) = state.store.as_deref() else {
        fail(state, "数据库不可用，Token 用量未索引");
        return;
    };
    if !roots.any_present() {
        fail(
            state,
            "找不到启用的数据源目录（DSH / Claude Code / Codex / OpenCode / Gemini CLI / Copilot CLI / OpenClaw；在 Token 设置里启用来源或填写根目录）",
        );
        return;
    }
    if rebuild {
        if let Err(err) = store.token_clear() {
            fail(state, &format!("重建失败：{err}"));
            return;
        }
        invalidate(state);
    }
    // 四家一起发现：缺失 / 不可读的来源静默跳过（例如本机没装 Claude Code）。
    let (files, changes) = match index::plan(store, roots) {
        Ok((files, changes)) => (files, changes),
        Err(err) => {
            fail(state, &format!("读取索引记录失败：{err}"));
            return;
        }
    };
    let total_files = files.len() as u32;

    let mut status = TokenStatus {
        available: true,
        error: None,
        indexing: !changes.is_empty(),
        indexed_files: 0,
        total_files,
        event_count: store.token_event_count().unwrap_or(0),
        last_scan_ms: state.status().last_scan_ms,
    };
    state.set_status(status.clone());
    state.emit();

    let threads = index::scan_threads();
    let mut errors = 0u32;
    let mut scanned = 0u32;
    for batch in changes.chunks(index::BATCH_FILES) {
        for (path, result) in scan_sources_chunk(batch, threads) {
            scanned = scanned.saturating_add(1);
            let planned = batch.iter().find(|file| file.path == path);
            match result {
                Ok(scan) => {
                    let Some(planned) = planned else {
                        errors = errors.saturating_add(1);
                        continue;
                    };
                    if let Err(err) = index::persist(store, planned, &scan, now_ms()) {
                        eprintln!("yilan: token 写入失败 {err}");
                        errors = errors.saturating_add(1);
                        continue;
                    }
                }
                Err(err) => {
                    // 只记路径与计数，不打印行内容。
                    eprintln!("yilan: token {err}");
                    errors = errors.saturating_add(1);
                }
            }
        }
        status.indexing = true;
        status.indexed_files = scanned;
        status.event_count = store.token_event_count().unwrap_or(0);
        state.set_status(status.clone());
        state.emit();
    }

    let changed = !changes.is_empty() || rebuild;
    if changed {
        reload_loaded(state, store);
    }
    status.indexing = false;
    status.indexed_files = total_files;
    status.event_count = store.token_event_count().unwrap_or(0);
    status.last_scan_ms = Some(now_ms());
    status.error = (errors > 0).then(|| format!("{errors} 个文件解码失败，已跳过"));
    state.set_status(status);
    state.emit();
}

/// 扫描到变化后，只刷新「已经加载过」的窗口；没加载过不读（保持低常驻内存）。
fn reload_loaded(state: &TokenState, store: &Store) {
    let since = match state.events.read() {
        Ok(slot) => slot.as_ref().map(|cached| cached.since_ms),
        Err(_) => None,
    };
    let Some(since) = since else {
        return;
    };
    match store.token_events_since(since) {
        Ok(events) => {
            if let Ok(mut slot) = state.events.write() {
                *slot = Some(LoadedEvents {
                    since_ms: since,
                    events: Arc::new(events),
                });
            }
            state.invalidate_menubar_cache();
        }
        Err(err) => eprintln!("yilan: token 读取事件失败 {err}"),
    }
}

fn invalidate(state: &TokenState) {
    if let Ok(mut slot) = state.events.write() {
        *slot = None;
    }
    state.invalidate_menubar_cache();
}

/// 今日 / 7 天快照 → 菜单栏 Token 三项；命中率缺失保持 `None`（渲染 `—`，不伪造 0%）。
fn menubar_token_from(today: &TokenSnapshot, week: &TokenSnapshot) -> MenubarToken {
    MenubarToken {
        today: Some(today.totals.usage.total()),
        week: Some(week.totals.usage.total()),
        cache_hit_rate: today
            .cache_hit_rate
            .filter(|rate| rate.is_finite())
            .map(|rate| rate as f32),
    }
}

fn fail(state: &TokenState, message: &str) {
    let mut status = state.status();
    status.available = false;
    status.indexing = false;
    status.error = Some(message.to_string());
    state.set_status(status);
    state.emit();
}

fn initial_status(roots: &SourceRoots, db_ready: bool) -> TokenStatus {
    let available = db_ready && roots.any_present();
    let error = if !db_ready {
        Some("数据库不可用".to_string())
    } else if available {
        None
    } else {
        Some("找不到数据源目录（DSH / Claude Code / Codex / OpenCode / Gemini CLI / Copilot CLI / OpenClaw）".to_string())
    };
    TokenStatus {
        available,
        error,
        ..TokenStatus::default()
    }
}

/// 后台按 24h TTL 刷新定价快照（新鲜缓存 / 离线时不发请求）；变化后发事件让面板重取。
fn spawn_pricing_refresh(state: Arc<TokenState>) {
    tauri::async_runtime::spawn_blocking(move || {
        if state.refresh_pricing_if_stale() {
            state.emit();
        }
    });
}

/// 读覆盖表后的内嵌定价表（面板单测用；在线刷新路径见 `pricing` 模块）。
#[cfg(test)]
fn load_pricing_from(path: Option<&std::path::Path>) -> PriceTable {
    let table = PriceTable::load(path);
    if let Some(error) = table.override_error() {
        eprintln!("yilan: 定价覆盖表未生效 {error}");
    }
    table
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use yilan_core::token::model::TokenUsage;
    use yilan_core::token::{snapshot_with, TokenDimension, TokenRange};

    /// 2026-12-13 20:08:58 +08:00
    const NOW: i64 = 1_797_163_738_000;

    fn one_million_input() -> Vec<TokenEvent> {
        vec![TokenEvent {
            session_id: "s".to_string(),
            cwd: "/w/a".to_string(),
            provider: "deepseek-account".to_string(),
            model: "deepseek-flash".to_string(),
            ts_ms: NOW - 1_000,
            usage: TokenUsage {
                uncached_in: 1_000_000,
                output: 0,
                cache_read: 0,
                cache_write: 0,
            },
        }]
    }

    fn temp_override(tag: &str, body: &str) -> std::path::PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|value| value.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("yilan-gui-pricing-{tag}-{nanos}"));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("token-pricing.json");
        std::fs::write(&path, body).unwrap();
        path
    }

    /// 面板取数走 `TokenState::snapshot` → `snapshot_with(&self.pricing)`；
    /// 这里用同一对函数证明「覆盖表把单价翻倍 → 面板成本翻倍」。
    #[test]
    fn override_file_doubles_snapshot_cost() {
        let events = one_million_input();
        let embedded = load_pricing_from(None);
        let base = snapshot_with(
            TokenRange::Today,
            TokenDimension::Project,
            NOW,
            &events,
            &embedded,
        );
        let base_cost = base.cost.expect("内嵌表能定价").total;
        assert!(
            (base_cost - 0.15).abs() < 1e-12,
            "1M × 0.15/M，实际 {base_cost}"
        );

        let path = temp_override(
            "double",
            r#"{"models":{"deepseek-flash":{"input":0.3,"output":1.2,"cache_read":0.006}}}"#,
        );
        let table = load_pricing_from(Some(&path));
        assert_eq!(table.override_error(), None);
        let doubled = snapshot_with(
            TokenRange::Today,
            TokenDimension::Project,
            NOW,
            &events,
            &table,
        );
        let doubled_cost = doubled.cost.expect("覆盖表能定价").total;
        assert!(
            (doubled_cost - base_cost * 2.0).abs() < 1e-12,
            "覆盖表翻倍后成本应翻倍：{base_cost} → {doubled_cost}"
        );
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn corrupt_override_falls_back_to_embedded() {
        let path = temp_override("broken", "{oops");
        let table = load_pricing_from(Some(&path));
        assert!(table.override_error().is_some());
        assert!(
            (table
                .cost(
                    "deepseek-flash",
                    &TokenUsage {
                        uncached_in: 1_000_000,
                        output: 0,
                        cache_read: 0,
                        cache_write: 0
                    }
                )
                .unwrap()
                .total
                - 0.15)
                .abs()
                < 1e-12
        );
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }
    #[test]
    fn initial_status_is_available_with_any_single_source_root() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|value| value.as_nanos())
            .unwrap_or(0);
        let base =
            std::env::temp_dir().join(format!("yilan-gui-roots-{}-{nanos}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join(".claude").join("projects")).unwrap();
        let roots = SourceRoots::from_home(&base);
        assert!(roots.any_present(), "只有 Claude Code 目录也算有来源");
        let status = initial_status(&roots, true);
        assert!(status.available);
        assert_eq!(status.error, None);
        let no_db = initial_status(&roots, false);
        assert!(!no_db.available);
        assert_eq!(no_db.error.as_deref(), Some("数据库不可用"));
        let empty = SourceRoots::from_home(&base.join("missing-home"));
        let status = initial_status(&empty, true);
        assert!(!status.available);
        assert!(status.error.unwrap_or_default().contains("数据源目录"));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn wait_timeout_stops_periodic_scan_when_disabled_and_tracks_elapsed_interval() {
        assert_eq!(
            wait_timeout(false, 300_000, Duration::from_secs(10)),
            None,
            "autoIndex 关闭时不设周期超时"
        );
        assert_eq!(
            wait_timeout(true, 300_000, Duration::ZERO),
            Some(Duration::from_millis(300_000))
        );
        assert_eq!(
            wait_timeout(true, 60_000, Duration::from_secs(20)),
            Some(Duration::from_secs(40)),
            "距上次扫描已过 20s → 只再等 40s"
        );
        assert_eq!(
            wait_timeout(true, 60_000, Duration::from_secs(120)),
            Some(Duration::ZERO),
            "已超期 → 立即补扫一次（扫描后重新计时，不会 busy loop）"
        );
    }

    #[test]
    fn default_settings_enable_all_sources_in_effective_roots() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|value| value.as_nanos())
            .unwrap_or(0);
        let base = std::env::temp_dir().join(format!(
            "yilan-gui-settings-roots-{}-{nanos}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join(".claude").join("projects")).unwrap();
        let raw = SourceRoots::from_home(&base);
        let defaults = SettingsV2::default();
        let effective = index::effective_roots(raw.clone(), &defaults);
        assert!(effective.claude_code.is_some(), "claude-code 默认启用");
        assert!(effective.dsh.is_some());
        assert!(effective.any_present(), "默认启用的 claude 目录应被发现");
        let status = initial_status(&effective, true);
        assert!(status.available);
        assert_eq!(status.error, None);
        // 默认 autoIndex 保持既有 60s 后台行为。
        assert!(defaults.token.auto_index.enabled);
        assert_eq!(defaults.token.auto_index.interval, 60_000);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn menubar_token_from_snapshots_uses_today_and_week_totals() {
        let events = one_million_input();
        let pricing = load_pricing_from(None);
        let today = snapshot_with(
            TokenRange::Today,
            TokenDimension::Project,
            NOW,
            &events,
            &pricing,
        );
        let week = snapshot_with(
            TokenRange::Days7,
            TokenDimension::Project,
            NOW,
            &events,
            &pricing,
        );
        let token = menubar_token_from(&today, &week);
        assert_eq!(token.today, Some(1_000_000));
        assert_eq!(token.week, Some(1_000_000));
        // 只有未缓存输入（cache_read = 0），分母非 0 → 真实命中率 0%。
        assert_eq!(token.cache_hit_rate, Some(0.0));

        // 空事件：真实总量 0；命中率分母为 0 → None（渲染 —，不伪造 0%）。
        let empty_today = snapshot_with(
            TokenRange::Today,
            TokenDimension::Project,
            NOW,
            &[],
            &pricing,
        );
        let empty_week = snapshot_with(
            TokenRange::Days7,
            TokenDimension::Project,
            NOW,
            &[],
            &pricing,
        );
        let empty = menubar_token_from(&empty_today, &empty_week);
        assert_eq!(empty.today, Some(0));
        assert_eq!(empty.week, Some(0));
        assert_eq!(empty.cache_hit_rate, None);
    }
}
