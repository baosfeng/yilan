//! Tauri 命令：失败一律返回 null / 空数组 / outcome，不 panic、不抛字符串错误。

use std::sync::Arc;

use tauri::{AppHandle, State};
use yilan_core::clipboard::{
    clamp_list_limit, clamp_offset, clamp_search_limit, model::reason, rank_rows, ClipFilter,
    ClipItem, ClipPasteResult, ClipSettings, ClipStack, ClipStatus, SEARCH_CANDIDATES,
};

use super::{capture, emit_changed, emit_status, images, now_secs, paste, ClipboardState};

#[tauri::command]
pub fn clipboard_list(
    kind: Option<String>,
    limit: Option<i64>,
    offset: Option<i64>,
    state: State<'_, Arc<ClipboardState>>,
) -> Vec<ClipItem> {
    let limit = clamp_list_limit(limit);
    if limit <= 0 {
        return Vec::new();
    }
    let filter = ClipFilter::parse(kind.as_deref());
    let Some(store) = state.store.as_ref() else {
        return Vec::new();
    };
    match store.list(filter.kind(), limit, clamp_offset(offset)) {
        Ok(rows) => rows.iter().map(|row| state.item(row)).collect(),
        Err(err) => {
            eprintln!("yilan: 列表查询失败 {err}");
            Vec::new()
        }
    }
}

#[tauri::command]
pub fn clipboard_get(id: String, state: State<'_, Arc<ClipboardState>>) -> Option<ClipItem> {
    let store = state.store.as_ref()?;
    match store.get(&id) {
        Ok(row) => row.as_ref().map(|row| state.item(row)),
        Err(err) => {
            eprintln!("yilan: 单条查询失败 {err}");
            None
        }
    }
}

#[tauri::command]
pub fn clipboard_search(
    query: String,
    kind: Option<String>,
    limit: Option<i64>,
    state: State<'_, Arc<ClipboardState>>,
) -> Vec<ClipItem> {
    let limit = clamp_search_limit(limit);
    if limit <= 0 {
        return Vec::new();
    }
    let filter = ClipFilter::parse(kind.as_deref());
    let Some(store) = state.store.as_ref() else {
        return Vec::new();
    };
    if query.trim().is_empty() {
        return store
            .list(filter.kind(), limit, 0)
            .map(|rows| rows.iter().map(|row| state.item(row)).collect())
            .unwrap_or_default();
    }
    let candidates = match store.search_candidates(&query, filter.kind(), SEARCH_CANDIDATES) {
        Ok(rows) => rows,
        Err(err) => {
            eprintln!("yilan: 搜索预筛失败，退回全量 {err}");
            store
                .list(filter.kind(), SEARCH_CANDIDATES, 0)
                .unwrap_or_default()
        }
    };
    let mut ranked = rank_rows(&query, candidates);
    ranked.truncate(limit as usize);
    ranked.iter().map(|row| state.item(row)).collect()
}

#[tauri::command]
pub fn clipboard_delete(id: String, app: AppHandle, state: State<'_, Arc<ClipboardState>>) -> bool {
    let Some(store) = state.store.as_ref() else {
        return false;
    };
    let row = match store.delete(&id) {
        Ok(Some(row)) => row,
        Ok(None) => return false,
        Err(err) => {
            eprintln!("yilan: 删除失败 {err}");
            return false;
        }
    };
    if let Some(dir) = state.images_dir.as_deref() {
        images::remove_image_files(dir, &row.content_hash);
    }
    emit_changed(&app, reason::DELETED, store.count().unwrap_or(0));
    true
}

#[tauri::command]
pub fn clipboard_clear(
    keep_pinned: Option<bool>,
    app: AppHandle,
    state: State<'_, Arc<ClipboardState>>,
) -> u32 {
    let Some(store) = state.store.as_ref() else {
        return 0;
    };
    let rows = match store.clear(keep_pinned.unwrap_or(false)) {
        Ok(rows) => rows,
        Err(err) => {
            eprintln!("yilan: 清空失败 {err}");
            return 0;
        }
    };
    let count = rows.len() as u32;
    super::reclaim_rows(&state, &rows);
    emit_changed(&app, reason::CLEARED, store.count().unwrap_or(0));
    count
}

#[tauri::command]
pub fn clipboard_set_pinned(
    id: String,
    pinned: bool,
    app: AppHandle,
    state: State<'_, Arc<ClipboardState>>,
) -> Option<ClipItem> {
    let store = state.store.as_ref()?;
    let row = match store.set_pinned(&id, pinned, now_secs()) {
        Ok(row) => row,
        Err(err) => {
            eprintln!("yilan: 收藏失败 {err}");
            None
        }
    }?;
    emit_changed(&app, reason::PINNED, store.count().unwrap_or(0));
    Some(state.item(&row))
}

#[tauri::command]
pub fn clipboard_stack_list(state: State<'_, Arc<ClipboardState>>) -> ClipStack {
    stack_snapshot(&state)
}

#[tauri::command]
pub fn clipboard_stack_push(
    id: String,
    app: AppHandle,
    state: State<'_, Arc<ClipboardState>>,
) -> ClipStack {
    if let Some(store) = state.store.as_ref() {
        if let Err(err) = store.stack_push(&id) {
            eprintln!("yilan: 入栈失败 {err}");
        }
    }
    emit_stack(&app, &state);
    stack_snapshot(&state)
}

#[tauri::command]
pub fn clipboard_stack_clear(app: AppHandle, state: State<'_, Arc<ClipboardState>>) -> ClipStack {
    if let Some(store) = state.store.as_ref() {
        if let Err(err) = store.stack_clear() {
            eprintln!("yilan: 清空栈失败 {err}");
        }
    }
    emit_stack(&app, &state);
    stack_snapshot(&state)
}

#[tauri::command]
pub fn clipboard_paste(
    id: String,
    mode: String,
    plain_text: Option<bool>,
    app: AppHandle,
    state: State<'_, Arc<ClipboardState>>,
) -> ClipPasteResult {
    paste::paste(&app, &state, &id, &mode, plain_text.unwrap_or(false))
}

#[tauri::command]
pub fn clipboard_capture_now(
    app: AppHandle,
    state: State<'_, Arc<ClipboardState>>,
) -> Option<ClipItem> {
    let item = match capture::capture_once(&app, &state) {
        Ok(item) => item,
        Err(err) => {
            eprintln!("yilan: 手动采集失败 {err}");
            None
        }
    };
    capture::prune_count(&app, &state);
    item
}

#[tauri::command]
pub fn clipboard_set_paused(
    paused: bool,
    minutes: Option<i64>,
    app: AppHandle,
    state: State<'_, Arc<ClipboardState>>,
) -> ClipStatus {
    let mut settings = state.clip_settings();
    settings.paused = paused;
    settings.paused_until = match minutes.filter(|value| *value > 0) {
        Some(minutes) if paused => now_secs() + minutes as f64 * 60.0,
        _ => 0.0,
    };
    state.settings.update_clipboard(settings);
    emit_status(&app, &state);
    state.status()
}

#[tauri::command]
pub fn clipboard_status(state: State<'_, Arc<ClipboardState>>) -> ClipStatus {
    state.status()
}

#[tauri::command]
pub fn clipboard_settings_get(state: State<'_, Arc<ClipboardState>>) -> ClipSettings {
    state.clip_settings().normalized()
}

#[tauri::command]
pub fn clipboard_settings_set(
    settings: ClipSettings,
    app: AppHandle,
    state: State<'_, Arc<ClipboardState>>,
) -> ClipSettings {
    let mut incoming = settings.normalized();
    let current = state.clip_settings();
    // 暂停状态只由 clipboard_set_paused 管理，设置写入不误清。
    incoming.paused = current.paused;
    incoming.paused_until = current.paused_until;
    let saved = state.settings.update_clipboard(incoming);
    emit_status(&app, &state);
    saved
}

#[tauri::command]
pub fn clipboard_thumbnail(id: String, state: State<'_, Arc<ClipboardState>>) -> Option<String> {
    let store = state.store.as_ref()?;
    let row = store.get(&id).ok().flatten()?;
    let file = row.image_file.as_deref()?;
    let dir = state.images_dir.as_deref()?;
    let original = dir.join(file);
    let thumb = dir.join(format!("{}_thumb.png", row.content_hash));
    if !images::ensure_thumbnail(&original, &thumb) {
        return None;
    }
    Some(thumb.to_string_lossy().into_owned())
}

fn stack_snapshot(state: &ClipboardState) -> ClipStack {
    let ids = state
        .store
        .as_ref()
        .and_then(|store| store.stack_ids().ok())
        .unwrap_or_default();
    let total = ids.len() as i64;
    ClipStack {
        ordered_ids: ids,
        total,
    }
}

fn emit_stack(app: &AppHandle, state: &ClipboardState) {
    let count = state
        .store
        .as_ref()
        .and_then(|store| store.count().ok())
        .unwrap_or(0);
    emit_changed(app, reason::STACK, count);
}
