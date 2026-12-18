//! 剪贴板业务编排：状态、采集线程、图片落盘与回收、命令与事件。

pub mod backup;
pub mod capture;
pub mod commands;
pub mod hotkey;
pub mod images;
pub mod ocr;
pub mod paste;

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::SyncSender;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use tauri::{AppHandle, Emitter, Manager};
use yilan_core::clipboard::{
    is_rich, text_kind, ClipChangedEvent, ClipItem, ClipKind, ClipRow, ClipSettings, ClipStatus,
    ClipboardAccess,
};
use yilan_platform::clipboard::{backend, ClipboardPort, SourceApp};
use yilan_platform::paths;
use yilan_store::Store;

use crate::state::SettingsState;

pub const CHANGED_EVENT: &str = "clipboard:changed";
pub const STATUS_EVENT: &str = "clipboard:status";

pub struct ClipboardState {
    pub store: Option<Arc<Store>>,
    pub settings: Arc<SettingsState>,
    pub port: Arc<dyn ClipboardPort>,
    pub images_dir: Option<PathBuf>,
    pub running: AtomicBool,
    pub db_ready: AtomicBool,
    pub clipboard_ok: AtomicBool,
    pub target: Mutex<Option<SourceApp>>,
    /// 热键运行态（M12.7）：上一轮注册的键 + 最近一次可用性结果。
    pub hotkey: Mutex<hotkey::HotkeyRuntime>,
    /// 图片 OCR 有界队列发送端（M16.1）；由 `init()` 里 `ocr::start` 注册。
    pub ocr_tx: OnceLock<SyncSender<ocr::OcrJob>>,
}

impl ClipboardState {
    pub fn new(settings: Arc<SettingsState>) -> Arc<Self> {
        let store = paths::clipboard_db_path().and_then(|path| match Store::open(&path) {
            Ok(store) => Some(Arc::new(store)),
            Err(err) => {
                eprintln!("yilan: 打开剪贴板数据库失败 {err}");
                None
            }
        });
        let images_dir = paths::clipboard_images_dir();
        if let Some(dir) = images_dir.as_deref() {
            if let Err(err) = fs::create_dir_all(dir) {
                eprintln!("yilan: 创建图片目录失败 {dir:?} {err}");
            }
        }
        Arc::new(Self {
            db_ready: AtomicBool::new(store.is_some()),
            store,
            settings,
            port: Arc::from(backend()),
            images_dir,
            running: AtomicBool::new(false),
            clipboard_ok: AtomicBool::new(true),
            target: Mutex::new(None),
            hotkey: Mutex::new(hotkey::HotkeyRuntime::default()),
            ocr_tx: OnceLock::new(),
        })
    }

    pub fn clip_settings(&self) -> ClipSettings {
        self.settings.current_clipboard()
    }

    /// 记住唤起前的目标 App（必须在面板成为 key window 之前调用）。
    pub fn record_target(&self) {
        if let Ok(mut slot) = self.target.lock() {
            *slot = self.port.frontmost();
        }
    }

    pub fn target_bundle(&self) -> Option<String> {
        self.target
            .lock()
            .ok()
            .and_then(|slot| slot.as_ref().and_then(|app| app.bundle_id.clone()))
    }

    /// 持久化行 → 前端条目（图片拼绝对路径）。
    pub fn item(&self, row: &ClipRow) -> ClipItem {
        let image_path = self.absolute_image(row.image_file.as_deref());
        let thumb_path = image_path.as_ref().and_then(|_| {
            let thumb = self
                .images_dir
                .as_deref()
                .map(|dir| dir.join(format!("{}_thumb.png", row.content_hash)))?;
            thumb.exists().then(|| thumb.to_string_lossy().into_owned())
        });
        ClipItem {
            id: row.id.clone(),
            kind: row.kind,
            text: row.text.clone(),
            preview: row.preview.clone(),
            image_path,
            thumb_path,
            image_width: row.image_width,
            image_height: row.image_height,
            size_bytes: self.image_size(row.image_file.as_deref()),
            text_kind: if row.kind == ClipKind::Text {
                row.text.as_deref().map(text_kind)
            } else {
                None
            },
            content_hash: row.content_hash.clone(),
            source_bundle_id: row.source_bundle_id.clone(),
            source_app_name: row.source_app_name.clone(),
            copy_count: row.copy_count,
            is_pinned: row.is_pinned,
            created_at: row.created_at,
            pinned_at: row.pinned_at,
            stack_position: row.stack_position,
            truncated: row.truncated,
            has_rich: is_rich(row.rtf.as_deref(), row.html.as_deref()),
            rtf_dropped: row.rtf_dropped,
            tags: row.tags.clone(),
            collection_ids: row.collection_ids.clone(),
            sort_order: row.sort_order,
            edited_at: row.edited_at,
            ocr_text: row.ocr_text.clone(),
            ocr_state: row.ocr_state,
            ranges: Vec::new(),
        }
    }

    pub fn absolute_image(&self, file: Option<&str>) -> Option<String> {
        let file = file?;
        let dir = self.images_dir.as_deref()?;
        Some(dir.join(file).to_string_lossy().into_owned())
    }

    fn image_size(&self, file: Option<&str>) -> Option<u64> {
        let file = file?;
        let dir = self.images_dir.as_deref()?;
        fs::metadata(dir.join(file)).ok().map(|meta| meta.len())
    }

    pub fn image_dir_bytes(&self) -> i64 {
        self.images_dir
            .as_deref()
            .map(images::dir_bytes)
            .unwrap_or(0)
    }

    pub fn status(&self) -> ClipStatus {
        let settings = self.clip_settings();
        let count = self
            .store
            .as_ref()
            .and_then(|store| store.count().ok())
            .unwrap_or(0);
        let text_bytes = self
            .store
            .as_ref()
            .and_then(|store| store.text_bytes().ok())
            .unwrap_or(0);
        let image_bytes = self.image_dir_bytes();
        let hotkey_status = self
            .hotkey
            .lock()
            .map(|runtime| runtime.status.clone())
            .unwrap_or_default();
        ClipStatus {
            running: self.running.load(Ordering::Relaxed),
            paused: settings.is_paused(now_secs()),
            paused_until: settings.paused_until,
            capture_mode: settings.capture_mode.clone(),
            db_ready: self.db_ready.load(Ordering::Relaxed),
            item_count: count,
            capacity_bytes: text_bytes + image_bytes,
            image_dir_bytes: image_bytes,
            accessibility: self.port.accessibility_trusted(),
            clipboard_access: if self.clipboard_ok.load(Ordering::Relaxed) {
                ClipboardAccess::Ok
            } else {
                ClipboardAccess::Unknown
            },
            hotkey_available: hotkey_status.state == "ok",
            hotkey_state: hotkey_status.state,
            hotkey_reason: hotkey_status.reason,
        }
    }
}

/// 注册状态并启动采集线程、启动清扫与快捷键。
pub fn init(app: &AppHandle, settings: Arc<SettingsState>) -> Arc<ClipboardState> {
    let state = ClipboardState::new(settings);
    app.manage(Arc::clone(&state));
    let _ = hotkey::install(app, Arc::clone(&state));
    ocr::start(app.clone(), Arc::clone(&state));
    capture::start(app.clone(), Arc::clone(&state));
    capture::start_sweep(app.clone(), Arc::clone(&state));
    state
}

pub fn emit_changed(app: &AppHandle, reason: &str, count: i64) {
    let payload = ClipChangedEvent {
        reason: reason.to_string(),
        item_count: count,
    };
    let _ = app.emit(CHANGED_EVENT, payload);
}

pub fn emit_status(app: &AppHandle, state: &ClipboardState) {
    let _ = app.emit(STATUS_EVENT, state.status());
}

pub fn now_secs() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs_f64())
        .unwrap_or(0.0)
}

/// 删除条目并回收其图片文件：先取路径、再删行、最后删文件。
pub fn delete_rows(state: &ClipboardState, rows: &[ClipRow]) -> usize {
    let Some(store) = state.store.as_ref() else {
        return 0;
    };
    let ids: Vec<String> = rows.iter().map(|row| row.id.clone()).collect();
    let deleted = store.delete_many(&ids).unwrap_or_default();
    reclaim_rows(state, &deleted);
    deleted.len()
}

/// 对已被删除的行回收图片文件（清空历史时行已由 clear 删除）。
pub fn reclaim_rows(state: &ClipboardState, rows: &[ClipRow]) {
    let Some(dir) = state.images_dir.as_deref() else {
        return;
    };
    for row in rows {
        images::remove_image_files(dir, &row.content_hash);
    }
}
