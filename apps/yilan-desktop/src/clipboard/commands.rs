//! Tauri 命令：失败一律返回 null / 空数组 / outcome，不 panic、不抛字符串错误。

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use tauri::{AppHandle, State};
use yilan_core::clipboard::{
    clamp_list_limit, clamp_offset, clamp_search_limit, model::reason, ClipExportResult,
    ClipFilter, ClipImportPreview, ClipImportResult, ClipItem, ClipPasteResult, ClipSearchResult,
    ClipSettings, ClipSource, ClipStack, ClipStatus, SearchMode, SourceFilter, SEARCH_CANDIDATES,
};

use super::backup::{self, BackupEnv};
use super::{capture, emit_changed, emit_status, images, now_secs, paste, ClipboardState};

/// 列表：类型 + 来源双过滤（M12.3）。`source` 为 bundle id，空来源用哨兵 `__none__`。
#[tauri::command]
pub fn clipboard_list(
    kind: Option<String>,
    source: Option<String>,
    limit: Option<i64>,
    offset: Option<i64>,
    state: State<'_, Arc<ClipboardState>>,
) -> Vec<ClipItem> {
    let limit = clamp_list_limit(limit);
    if limit <= 0 {
        return Vec::new();
    }
    let filter = ClipFilter::parse(kind.as_deref());
    let source = SourceFilter::parse(source.as_deref());
    let Some(store) = state.store.as_ref() else {
        return Vec::new();
    };
    match store.list(
        filter.kind(),
        source.sql_param(),
        limit,
        clamp_offset(offset),
    ) {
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

/// 老契约：返回 `ClipItem[]`，等价混合模式（未知 mode 归一 mixed）。
#[tauri::command]
pub fn clipboard_search(
    query: String,
    kind: Option<String>,
    source: Option<String>,
    limit: Option<i64>,
    state: State<'_, Arc<ClipboardState>>,
) -> Vec<ClipItem> {
    search_with(
        &state,
        &query,
        kind.as_deref(),
        source.as_deref(),
        limit,
        SearchMode::Mixed,
    )
    .items
}

/// 搜索（M12.2 + M12.3）：带模式、来源过滤与可恢复错误（非法正则 → `error` 非空、`items` 为空数组）。
#[tauri::command]
pub fn clipboard_search_mode(
    query: String,
    kind: Option<String>,
    source: Option<String>,
    limit: Option<i64>,
    mode: Option<String>,
    state: State<'_, Arc<ClipboardState>>,
) -> ClipSearchResult {
    let mode = SearchMode::parse(mode.as_deref());
    search_with(
        &state,
        &query,
        kind.as_deref(),
        source.as_deref(),
        limit,
        mode,
    )
}

/// 最近来源（M12.3）：条数 + 名字，按最后一次出现时间倒序；空来源也在列表里（显示「—」）。
#[tauri::command]
pub fn clipboard_sources(
    limit: Option<i64>,
    state: State<'_, Arc<ClipboardState>>,
) -> Vec<ClipSource> {
    let limit = limit.unwrap_or(8).clamp(1, 30);
    let Some(store) = state.store.as_ref() else {
        return Vec::new();
    };
    match store.source_facets(limit) {
        Ok(sources) => sources,
        Err(err) => {
            eprintln!("yilan: 来源聚合失败 {err}");
            Vec::new()
        }
    }
}

fn search_with(
    state: &ClipboardState,
    query: &str,
    kind: Option<&str>,
    source: Option<&str>,
    limit: Option<i64>,
    mode: SearchMode,
) -> ClipSearchResult {
    let limit = clamp_search_limit(limit);
    if limit <= 0 {
        return ClipSearchResult::ok(Vec::new(), mode.as_str());
    }
    let filter = ClipFilter::parse(kind);
    let source = SourceFilter::parse(source);
    let Some(store) = state.store.as_ref() else {
        return ClipSearchResult::failed("历史暂不可用", mode.as_str());
    };
    if query.trim().is_empty() {
        let items = store
            .list(filter.kind(), source.sql_param(), limit, 0)
            .map(|rows| rows.iter().map(|row| state.item(row)).collect())
            .unwrap_or_default();
        return ClipSearchResult::ok(items, mode.as_str());
    }

    // 精确 / 模糊用 LIKE 预筛；正则（含混合）并上最近 500 条，否则正则命中的条目会被 LIKE 筛掉。
    let mut candidates = match store.search_candidates(
        query,
        filter.kind(),
        source.sql_param(),
        SEARCH_CANDIDATES,
    ) {
        Ok(rows) => rows,
        Err(err) => {
            eprintln!("yilan: 搜索预筛失败，退回全量 {err}");
            store
                .list(filter.kind(), source.sql_param(), SEARCH_CANDIDATES, 0)
                .unwrap_or_default()
        }
    };
    if matches!(mode, SearchMode::Regex | SearchMode::Mixed) {
        let recent = store
            .list(filter.kind(), source.sql_param(), SEARCH_CANDIDATES, 0)
            .unwrap_or_default();
        let mut known: HashSet<String> = candidates.iter().map(|row| row.id.clone()).collect();
        for row in recent {
            if known.insert(row.id.clone()) {
                candidates.push(row);
            }
        }
    }

    match yilan_core::clipboard::search_rows(query, mode, candidates) {
        Ok(mut rows) => {
            rows.truncate(limit as usize);
            ClipSearchResult::ok(
                rows.iter().map(|row| state.item(row)).collect(),
                mode.as_str(),
            )
        }
        Err(err) => ClipSearchResult::failed(err.message(), mode.as_str()),
    }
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

/// 导出整库：默认 `~/Downloads/yilan-clipboard/yilan-clipboard-<stamp>/`，返回包目录路径。
#[tauri::command]
pub fn clipboard_export(
    target_dir: Option<String>,
    state: State<'_, Arc<ClipboardState>>,
) -> ClipExportResult {
    let Some(store) = state.store.as_ref() else {
        return ClipExportResult::failed("历史暂不可用");
    };
    let parent = match explicit_dir(target_dir) {
        Some(path) => path,
        None => match backup::default_root() {
            Some(path) => path,
            None => return ClipExportResult::failed("找不到下载目录，无法导出"),
        },
    };
    let db_path = yilan_platform::paths::clipboard_db_path();
    let env = BackupEnv {
        store,
        images_dir: state.images_dir.as_deref(),
        db_path: db_path.as_deref(),
    };
    backup::export(&env, &parent, now_secs())
}

/// 导入预检：只读清单，给用户确认「哪个包 / 多少条 / 备份落哪」。
#[tauri::command]
pub fn clipboard_import_preview(
    dir: Option<String>,
    state: State<'_, Arc<ClipboardState>>,
) -> ClipImportPreview {
    let Some(store) = state.store.as_ref() else {
        return ClipImportPreview::failed("历史暂不可用");
    };
    let db_path = yilan_platform::paths::clipboard_db_path();
    let env = BackupEnv {
        store,
        images_dir: state.images_dir.as_deref(),
        db_path: db_path.as_deref(),
    };
    backup::preview(&env, explicit_dir(dir), now_secs())
}

/// 合并导入：先备份现有库，再单事务写入；失败整批回滚。
#[tauri::command]
pub fn clipboard_import(
    dir: Option<String>,
    app: AppHandle,
    state: State<'_, Arc<ClipboardState>>,
) -> ClipImportResult {
    let Some(store) = state.store.as_ref() else {
        return ClipImportResult::failed("历史暂不可用", "", None);
    };
    let target = match backup::resolve_bundle_dir(explicit_dir(dir)) {
        Ok(path) => path,
        Err(message) => return ClipImportResult::failed(message, "", None),
    };
    let db_path = yilan_platform::paths::clipboard_db_path();
    let env = BackupEnv {
        store,
        images_dir: state.images_dir.as_deref(),
        db_path: db_path.as_deref(),
    };
    let result = backup::import(&env, &target, now_secs());
    if result.ok {
        emit_changed(&app, reason::IMPORTED, store.count().unwrap_or(0));
    }
    result
}

/// 在访达中显示已导出的包目录（macOS `open -R`）。
#[tauri::command]
pub fn clipboard_reveal(path: String) -> bool {
    backup::reveal(Path::new(&path))
}

fn explicit_dir(value: Option<String>) -> Option<PathBuf> {
    value
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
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
