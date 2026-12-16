//! Token 用量后台索引：扫描 `~/.dsh/sessions`、增量入库、推送 `TokenStatus`。
//!
//! 职责边界：本模块只做编排（线程 / 事件 / 缓存）；解析与口径全部在
//! `yilan-token` 与 `yilan-core::token`，SQLite 在 `yilan-store`。

pub mod commands;
pub mod index;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, SystemTime};

use tauri::{AppHandle, Emitter, Manager};
use yilan_core::token::cost::{self, PriceTable};
use yilan_core::token::{
    source_of, TokenDetail, TokenDimension, TokenEvent, TokenRange, TokenSnapshot, TokenSource,
    TokenStatus,
};
use yilan_store::Store;
use yilan_token::{scan_sources_chunk, SourceRoots};

pub const TOKEN_EVENT: &str = "yilan://token-updated";

/// 增量轮询间隔：无变更时每轮只做目录遍历 + 元数据比对。
const SCAN_INTERVAL: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Debug)]
pub enum IndexRequest {
    Refresh,
    Rebuild,
}

pub struct TokenState {
    app: AppHandle,
    store: Option<Arc<Store>>,
    roots: SourceRoots,
    status: Mutex<TokenStatus>,
    events: RwLock<Arc<Vec<TokenEvent>>>,
    /// 定价表：内嵌子集 + 本地覆盖（`<config_dir>/yilan/token-pricing.json`），启动时读一次。
    pricing: PriceTable,
    request: Sender<IndexRequest>,
    rebuild: AtomicBool,
}

impl TokenState {
    pub fn status(&self) -> TokenStatus {
        self.status
            .lock()
            .map(|slot| slot.clone())
            .unwrap_or_default()
    }

    fn set_status(&self, next: TokenStatus) {
        if let Ok(mut slot) = self.status.lock() {
            *slot = next;
        }
    }

    fn emit(&self) {
        let _ = self.app.emit(TOKEN_EVENT, self.status());
    }

    fn events_snapshot(&self) -> Arc<Vec<TokenEvent>> {
        self.events
            .read()
            .map(|slot| Arc::clone(&slot))
            .unwrap_or_else(|_| Arc::new(Vec::new()))
    }

    pub fn snapshot(
        &self,
        range: Option<&str>,
        dimension: Option<&str>,
        source: Option<&str>,
    ) -> TokenSnapshot {
        let events = self.events_snapshot();
        // 显式传定价表：让「覆盖表」在面板里真的生效（不依赖进程内全局表）。
        yilan_core::token::aggregate::snapshot_with_source(
            TokenRange::parse(range.unwrap_or("today")),
            TokenDimension::parse(dimension),
            now_ms(),
            &events,
            &self.pricing,
            TokenSource::parse_filter(source),
        )
    }

    pub fn detail(
        &self,
        kind: Option<&str>,
        range: Option<&str>,
        bucket: Option<i64>,
        source: Option<&str>,
    ) -> TokenDetail {
        let events = self.events_snapshot();
        // 二级页与主屏共用同一来源筛选；"all" / 未知值 = 不过滤。
        let filtered: Vec<TokenEvent> = match TokenSource::parse_filter(source) {
            Some(wanted) => events
                .iter()
                .filter(|event| source_of(event) == wanted)
                .cloned()
                .collect(),
            None => (*events).clone(),
        };
        yilan_core::token::detail(
            yilan_core::token::DetailKind::parse(kind),
            TokenRange::parse(range.unwrap_or("today")),
            now_ms(),
            &filtered,
            bucket,
        )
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
}

/// 注册状态并启动后台索引线程。
pub fn init(app: &AppHandle, store: Option<Arc<Store>>) -> Arc<TokenState> {
    let roots = index::roots_from_env();
    let (sender, receiver) = mpsc::channel();
    let initial = initial_status(&roots, store.is_some());
    let state = Arc::new(TokenState {
        app: app.clone(),
        store,
        roots,
        status: Mutex::new(initial),
        events: RwLock::new(Arc::new(Vec::new())),
        pricing: load_pricing(),
        request: sender,
        rebuild: AtomicBool::new(false),
    });
    app.manage(Arc::clone(&state));
    spawn_indexer(Arc::clone(&state), receiver);
    state
}

fn spawn_indexer(state: Arc<TokenState>, receiver: Receiver<IndexRequest>) {
    std::thread::spawn(move || loop {
        let rebuild = state.rebuild.swap(false, Ordering::SeqCst);
        scan_once(&state, rebuild);
        match receiver.recv_timeout(SCAN_INTERVAL) {
            Ok(IndexRequest::Rebuild) => state.rebuild.store(true, Ordering::SeqCst),
            Ok(IndexRequest::Refresh) | Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    });
}

fn scan_once(state: &TokenState, rebuild: bool) {
    let Some(store) = state.store.as_deref() else {
        fail(state, "数据库不可用，Token 用量未索引");
        return;
    };
    if !state.roots.any_present() {
        fail(
            state,
            "找不到数据源目录（~/.dsh/sessions / ~/.claude/projects / ~/.codex/sessions / ~/.local/share/opencode）",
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
    let (files, changes) = match index::plan(store, &state.roots) {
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
    if changed || state.events_snapshot().is_empty() {
        reload(state, store);
    }
    status.indexing = false;
    status.indexed_files = total_files;
    status.event_count = store.token_event_count().unwrap_or(0);
    status.last_scan_ms = Some(now_ms());
    status.error = (errors > 0).then(|| format!("{errors} 个文件解码失败，已跳过"));
    state.set_status(status);
    state.emit();
}

fn reload(state: &TokenState, store: &Store) {
    let since = yilan_core::token::windows::load_start_ms(now_ms());
    match store.token_events_since(since) {
        Ok(events) => {
            if let Ok(mut slot) = state.events.write() {
                *slot = Arc::new(events);
            }
        }
        Err(err) => eprintln!("yilan: token 读取事件失败 {err}"),
    }
}

fn invalidate(state: &TokenState) {
    if let Ok(mut slot) = state.events.write() {
        *slot = Arc::new(Vec::new());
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
        Some("找不到数据源目录（~/.dsh/sessions / ~/.claude/projects / ~/.codex/sessions / OpenCode）".to_string())
    };
    TokenStatus {
        available,
        error,
        ..TokenStatus::default()
    }
}

/// 覆盖表路径：与 settings.json 同目录（`<config_dir>/yilan/token-pricing.json`）。
fn pricing_path() -> Option<PathBuf> {
    yilan_platform::paths::settings_path()?
        .parent()
        .map(|dir| dir.join(cost::OVERRIDE_FILE))
}

/// 启动时读一次定价表：覆盖文件存在则逐模型覆盖内嵌值，缺失 / 损坏都回落内嵌表。
fn load_pricing() -> PriceTable {
    load_pricing_from(pricing_path().as_deref())
}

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
}
