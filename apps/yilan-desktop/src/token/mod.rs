//! Token 用量后台索引：扫描 `~/.dsh/sessions`、增量入库、推送 `TokenStatus`。
//!
//! 职责边界：本模块只做编排（线程 / 事件 / 缓存）；解析与口径全部在
//! `yilan-token` 与 `yilan-core::token`，SQLite 在 `yilan-store`。

pub mod commands;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, SystemTime};

use tauri::{AppHandle, Emitter, Manager};
use yilan_core::token::cost::{self, PriceTable};
use yilan_core::token::{
    TokenDetail, TokenDimension, TokenEvent, TokenRange, TokenSnapshot, TokenStatus,
};
use yilan_store::Store;
use yilan_token::{discover, plan_changes, scan_chunk, FileScan, ScanMark};

pub const TOKEN_EVENT: &str = "yilan://token-updated";

/// 增量轮询间隔：无变更时每轮只做目录遍历 + 元数据比对。
const SCAN_INTERVAL: Duration = Duration::from_secs(60);
/// 每批并行扫描的文件数（同时决定进度事件密度）。
const BATCH_FILES: usize = 64;
const MAX_THREADS: usize = 8;

#[derive(Clone, Copy, Debug)]
pub enum IndexRequest {
    Refresh,
    Rebuild,
}

pub struct TokenState {
    app: AppHandle,
    store: Option<Arc<Store>>,
    root: Option<PathBuf>,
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

    pub fn snapshot(&self, range: Option<&str>, dimension: Option<&str>) -> TokenSnapshot {
        let events = self.events_snapshot();
        // 显式传定价表：让「覆盖表」在面板里真的生效（不依赖进程内全局表）。
        yilan_core::token::snapshot_with(
            TokenRange::parse(range.unwrap_or("today")),
            TokenDimension::parse(dimension),
            now_ms(),
            &events,
            &self.pricing,
        )
    }

    pub fn detail(
        &self,
        kind: Option<&str>,
        range: Option<&str>,
        bucket: Option<i64>,
    ) -> TokenDetail {
        let events = self.events_snapshot();
        yilan_core::token::detail(
            yilan_core::token::DetailKind::parse(kind),
            TokenRange::parse(range.unwrap_or("today")),
            now_ms(),
            &events,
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
    let root = sessions_root();
    let (sender, receiver) = mpsc::channel();
    let initial = initial_status(root.as_deref(), store.is_some());
    let state = Arc::new(TokenState {
        app: app.clone(),
        store,
        root,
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
    let Some(root) = state.root.as_deref() else {
        fail(state, "找不到数据源目录 ~/.dsh/sessions");
        return;
    };
    let files = match discover(root) {
        Ok(files) => files,
        Err(err) => {
            fail(state, &err.to_string());
            return;
        }
    };
    if rebuild {
        if let Err(err) = store.token_clear() {
            fail(state, &format!("重建失败：{err}"));
            return;
        }
        invalidate(state);
    }

    let marks = match store.scan_marks() {
        Ok(marks) => marks,
        Err(err) => {
            fail(state, &format!("读取索引记录失败：{err}"));
            return;
        }
    };
    let known: std::collections::HashMap<String, ScanMark> = marks
        .into_iter()
        .map(|(path, record)| {
            (
                path,
                ScanMark {
                    size: record.size,
                    mtime_ms: record.mtime_ms,
                },
            )
        })
        .collect();
    let changes = plan_changes(&files, &known);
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

    let threads = std::thread::available_parallelism()
        .map(|count| count.get())
        .unwrap_or(4)
        .min(MAX_THREADS);
    let mut errors = 0u32;
    let mut scanned = 0u32;
    for batch in changes.chunks(BATCH_FILES) {
        let paths: Vec<PathBuf> = batch.iter().map(|file| file.path.clone()).collect();
        for (path, result) in scan_chunk(&paths, threads) {
            scanned = scanned.saturating_add(1);
            let planned = batch.iter().find(|file| file.path == path);
            match result {
                Ok(scan) => {
                    let Some(planned) = planned else {
                        errors = errors.saturating_add(1);
                        continue;
                    };
                    if let Err(err) = persist(store, planned, &scan) {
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

/// 用**发现时**的 size / mtime 记账：文件在扫描期间继续增长时，下一轮会再次命中。
fn persist(
    store: &Store,
    planned: &yilan_token::SessionFile,
    scan: &FileScan,
) -> Result<(), String> {
    store
        .insert_token_events(&scan.events)
        .map_err(|err| err.to_string())?;
    store
        .record_scan(
            &planned.path.to_string_lossy(),
            Some(&scan.session_id),
            planned.size,
            planned.mtime_ms,
            now_ms(),
        )
        .map_err(|err| err.to_string())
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

fn initial_status(root: Option<&std::path::Path>, db_ready: bool) -> TokenStatus {
    let available = db_ready && root.is_some_and(|path| path.is_dir());
    let error = if !db_ready {
        Some("数据库不可用".to_string())
    } else if root.is_none() {
        Some("找不到数据源目录 ~/.dsh/sessions".to_string())
    } else if available {
        None
    } else {
        Some(format!(
            "数据源目录不存在：{}",
            root.map(|path| path.display().to_string())
                .unwrap_or_default()
        ))
    };
    TokenStatus {
        available,
        error,
        ..TokenStatus::default()
    }
}

/// DSH 会话目录；不依赖平台层，缺 HOME 时返回 None。
fn sessions_root() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
    Some(PathBuf::from(home).join(".dsh").join("sessions"))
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
}
