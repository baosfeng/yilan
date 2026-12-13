//! 采集轮询：三档节拍、暂停、单次错误只跳过本轮。

use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use tauri::AppHandle;
use yilan_core::clipboard::{
    capacity_prune_ids, count_prune_ids, normalize_text, poll_interval_ms, preview_text,
    sha256_hex, summarize_files, truncate_paths, CapacityEntry, ClipDraft, ClipItem, ClipKind,
    ClipRow, MAX_FILE_PATHS, TEXT_MAX_BYTES,
};
use yilan_platform::clipboard::ClipboardContent;

use super::{delete_rows, emit_changed, images, now_secs, ClipboardState};

/// 采集启动：单次错误只跳过本轮，线程不退出。
pub fn start(app: AppHandle, state: Arc<ClipboardState>) {
    thread::spawn(move || run(app, state));
}

fn run(app: AppHandle, state: Arc<ClipboardState>) {
    state
        .running
        .store(true, std::sync::atomic::Ordering::Relaxed);
    let mut last_count = state.port.change_count().unwrap_or(-1);
    let mut last_capacity = Instant::now() - Duration::from_secs(60);
    loop {
        let settings = state.clip_settings();
        if settings.is_paused(now_secs()) {
            thread::sleep(Duration::from_millis(500));
            continue;
        }

        match state.port.change_count() {
            Some(count) => {
                state
                    .clipboard_ok
                    .store(true, std::sync::atomic::Ordering::Relaxed);
                if count != last_count {
                    last_count = count;
                    match capture_once(&app, &state) {
                        Ok(Some(_)) => {
                            prune_count(&app, &state);
                        }
                        Ok(None) => {}
                        Err(err) => eprintln!("yilan: 采集失败（本轮跳过）{err}"),
                    }
                }
            }
            None => state
                .clipboard_ok
                .store(false, std::sync::atomic::Ordering::Relaxed),
        }

        if last_capacity.elapsed() >= Duration::from_secs(60) {
            prune_capacity(&app, &state);
            last_capacity = Instant::now();
        }

        let interval = poll_interval_ms(state.port.idle_seconds(), state.port.is_app_frontmost());
        thread::sleep(Duration::from_millis(interval.max(250)));
    }
}

/// 立即采集一次（手动 / 按需）；失败返回 Err 由命令层记日志。
pub fn capture_once(app: &AppHandle, state: &ClipboardState) -> Result<Option<ClipItem>, String> {
    let settings = state.clip_settings();
    let read = state.port.read(&settings.ignored_bundle_ids)?;
    if read.hidden {
        return Ok(None);
    }
    let Some(content) = read.content else {
        return Ok(None);
    };
    let source = read.source.clone();
    let now = now_secs();
    let draft = match content {
        ClipboardContent::Text(text) => text_draft(&text, source.as_ref())?,
        ClipboardContent::Files(paths) => file_draft(&paths, source.as_ref())?,
        ClipboardContent::Image { bytes, .. } => image_draft(state, &bytes, source.as_ref())?,
    };
    let Some(draft) = draft else {
        return Ok(None);
    };
    let store = state.store.as_ref().ok_or("数据库不可用")?;
    let row = store.upsert(&draft, now).map_err(|err| err.to_string())?;
    let count = store.count().unwrap_or(0);
    emit_changed(app, CHANGED_REASON_CAPTURED, count);
    Ok(Some(state.item(&row)))
}

fn text_draft(
    text: &str,
    source: Option<&yilan_platform::clipboard::SourceApp>,
) -> Result<Option<ClipDraft>, String> {
    if text.trim().is_empty() {
        return Ok(None);
    }
    let (text, truncated) = normalize_text(text, TEXT_MAX_BYTES);
    let preview = preview_text(&text);
    if preview.is_empty() {
        return Ok(None);
    }
    Ok(Some(ClipDraft {
        kind: ClipKind::Text,
        content_hash: sha256_hex(text.as_bytes()),
        text: Some(text),
        preview,
        image_file: None,
        image_width: None,
        image_height: None,
        source_bundle_id: source.and_then(|app| app.bundle_id.clone()),
        source_app_name: source.and_then(|app| app.name.clone()),
        truncated,
    }))
}

fn file_draft(
    paths: &[std::path::PathBuf],
    source: Option<&yilan_platform::clipboard::SourceApp>,
) -> Result<Option<ClipDraft>, String> {
    let values: Vec<String> = paths
        .iter()
        .map(|path| path.to_string_lossy().into_owned())
        .collect();
    if values.is_empty() {
        return Ok(None);
    }
    let (kept, omitted) = truncate_paths(values, MAX_FILE_PATHS);
    let preview = summarize_files(&kept, omitted);
    let text = kept.join("\n");
    Ok(Some(ClipDraft {
        kind: ClipKind::File,
        content_hash: sha256_hex(text.as_bytes()),
        text: Some(text),
        preview,
        image_file: None,
        image_width: None,
        image_height: None,
        source_bundle_id: source.and_then(|app| app.bundle_id.clone()),
        source_app_name: source.and_then(|app| app.name.clone()),
        truncated: omitted > 0,
    }))
}

fn image_draft(
    state: &ClipboardState,
    bytes: &[u8],
    source: Option<&yilan_platform::clipboard::SourceApp>,
) -> Result<Option<ClipDraft>, String> {
    let dir = state.images_dir.as_deref().ok_or("图片目录不可用")?;
    let Some(prepared) = images::prepare(bytes, dir) else {
        return Ok(None);
    };
    Ok(Some(ClipDraft {
        kind: ClipKind::Image,
        content_hash: prepared.hash,
        text: None,
        preview: prepared.preview,
        image_file: prepared.file,
        image_width: Some(prepared.width),
        image_height: Some(prepared.height),
        source_bundle_id: source.and_then(|app| app.bundle_id.clone()),
        source_app_name: source.and_then(|app| app.name.clone()),
        truncated: false,
    }))
}

/// 条数 + 保留期清理（每次写库后执行）。
pub fn prune_count(app: &AppHandle, state: &ClipboardState) -> usize {
    let Some(store) = state.store.as_ref() else {
        return 0;
    };
    let settings = state.clip_settings();
    let rows = match store.non_pinned() {
        Ok(rows) => rows,
        Err(err) => {
            eprintln!("yilan: 清理查询失败 {err}");
            return 0;
        }
    };
    let entries: Vec<CapacityEntry> = rows
        .iter()
        .map(|row| CapacityEntry {
            id: row.id.clone(),
            created_at: row.created_at,
            bytes: 0,
            pinned: false,
        })
        .collect();
    let ids = count_prune_ids(
        &entries,
        now_secs(),
        settings.max_items,
        settings.retention_days,
    );
    remove_by_ids(app, state, &rows, &ids)
}

/// 容量清理（启动时 + 每 60s）。
pub fn prune_capacity(app: &AppHandle, state: &ClipboardState) -> usize {
    let Some(store) = state.store.as_ref() else {
        return 0;
    };
    let Some(dir) = state.images_dir.as_deref() else {
        return 0;
    };
    let settings = state.clip_settings();
    let rows = match store.non_pinned() {
        Ok(rows) => rows,
        Err(err) => {
            eprintln!("yilan: 容量清理查询失败 {err}");
            return 0;
        }
    };
    let entries: Vec<CapacityEntry> = rows
        .iter()
        .map(|row| CapacityEntry {
            id: row.id.clone(),
            created_at: row.created_at,
            bytes: match row.image_file.as_deref() {
                Some(file) => images::file_bytes(dir, file),
                None => row
                    .text
                    .as_deref()
                    .map(|text| text.len() as i64)
                    .unwrap_or(0),
            },
            pinned: false,
        })
        .collect();
    let ids = capacity_prune_ids(&entries, settings.max_bytes);
    remove_by_ids(app, state, &rows, &ids)
}

fn remove_by_ids(
    app: &AppHandle,
    state: &ClipboardState,
    rows: &[ClipRow],
    ids: &[String],
) -> usize {
    if ids.is_empty() {
        return 0;
    }
    let doomed: Vec<ClipRow> = rows
        .iter()
        .filter(|row| ids.iter().any(|id| id == &row.id))
        .cloned()
        .collect();
    let deleted = delete_rows(state, &doomed);
    if deleted > 0 {
        let count = state
            .store
            .as_ref()
            .and_then(|store| store.count().ok())
            .unwrap_or(0);
        emit_changed(app, CHANGED_REASON_PRUNED, count);
    }
    deleted
}

/// 启动后延迟 5s：容量清理 + 孤儿清扫（只跑一次）。
pub fn start_sweep(app: AppHandle, state: Arc<ClipboardState>) {
    thread::spawn(move || {
        thread::sleep(Duration::from_secs(5));
        prune_capacity(&app, &state);
        let (Some(store), Some(dir)) = (state.store.as_ref(), state.images_dir.as_deref()) else {
            return;
        };
        let references = match store.image_references() {
            Ok(references) => references,
            Err(err) => {
                eprintln!("yilan: 孤儿清扫查询失败 {err}");
                return;
            }
        };
        let removed = images::sweep(dir, &references);
        if removed > 0 {
            let count = store.count().unwrap_or(0);
            emit_changed(&app, CHANGED_REASON_SWEEP, count);
        }
    });
}

pub const CHANGED_REASON_CAPTURED: &str = yilan_core::clipboard::model::reason::CAPTURED;
pub const CHANGED_REASON_PRUNED: &str = yilan_core::clipboard::model::reason::PRUNED;
pub const CHANGED_REASON_SWEEP: &str = yilan_core::clipboard::model::reason::SWEEP;
