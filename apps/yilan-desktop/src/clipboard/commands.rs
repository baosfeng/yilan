//! Tauri 命令：失败一律返回 null / 空数组 / outcome，不 panic、不抛字符串错误。

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use tauri::{AppHandle, State};
use yilan_core::clipboard::{
    clamp_list_limit, clamp_offset, clamp_search_limit, model::reason, render_now, ClipCollection,
    ClipEditResult, ClipExportResult, ClipFilter, ClipImportPreview, ClipImportResult, ClipItem,
    ClipKind, ClipLockResult, ClipLockStatus, ClipPasteResult, ClipSearchResult, ClipSettings,
    ClipSnippet, ClipSnippetInput, ClipSource, ClipStack, ClipStatus, ClipTag, PasteOutcome,
    SearchMode, SourceFilter, SEARCH_CANDIDATES,
};
use yilan_store::EditOutcome;

use super::backup::{self, BackupEnv};
use super::{capture, emit_changed, emit_status, images, now_secs, paste, ClipboardState};

/// 列表 / 搜索共用的过滤条件（M12.5）：全部 AND 叠加，None = 不过滤。
#[derive(Clone, Default)]
struct ClipQuery {
    kind: Option<ClipKind>,
    source: Option<String>,
    pinned: Option<bool>,
    tag: Option<String>,
    collection: Option<i64>,
}

impl ClipQuery {
    fn new(
        kind: Option<&str>,
        source: Option<&str>,
        pinned: Option<bool>,
        tag: Option<&str>,
        collection: Option<i64>,
    ) -> Self {
        let kind = ClipFilter::parse(kind).kind();
        let source = SourceFilter::parse(source).sql_param().map(str::to_string);
        let tag = tag
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string);
        Self {
            kind,
            source,
            pinned,
            tag,
            collection,
        }
    }
}

fn count_of(state: &ClipboardState) -> i64 {
    state
        .store
        .as_ref()
        .and_then(|store| store.count().ok())
        .unwrap_or(0)
}

/// 列表：类型 / 来源 / 收藏 / 标签 / 集合全部走后端过滤与排序（M12.5）。
/// `source` 为 bundle id，空来源用哨兵 `__none__`；`pinned=true` 时先 SQL 过滤收藏再 LIMIT。
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn clipboard_list(
    kind: Option<String>,
    source: Option<String>,
    pinned: Option<bool>,
    tag: Option<String>,
    collection: Option<i64>,
    limit: Option<i64>,
    offset: Option<i64>,
    state: State<'_, Arc<ClipboardState>>,
) -> Vec<ClipItem> {
    let limit = clamp_list_limit(limit);
    if limit <= 0 || state.is_locked() {
        return Vec::new();
    }
    let query = ClipQuery::new(
        kind.as_deref(),
        source.as_deref(),
        pinned,
        tag.as_deref(),
        collection,
    );
    let Some(store) = state.store.as_ref() else {
        return Vec::new();
    };
    let clipboard = state.settings.current().clipboard;
    let sort = yilan_core::clipboard::ClipSortMode::parse(Some(&clipboard.sort_mode));
    let pin_to = yilan_core::clipboard::ClipPinTo::parse(Some(&clipboard.pin_to));
    match store.list_sorted(
        query.kind,
        query.source.as_deref(),
        query.pinned,
        query.tag.as_deref(),
        query.collection,
        sort,
        pin_to,
        limit,
        clamp_offset(offset),
    ) {
        Ok(rows) => {
            // 历史 / 过期链接在列表返回后补抓（不阻塞命令；队列满即丢）。
            super::linkpreview::warm(state.inner(), &rows);
            rows.iter().map(|row| state.item(row)).collect()
        }
        Err(err) => {
            eprintln!("yilan: 列表查询失败 {err}");
            Vec::new()
        }
    }
}

#[tauri::command]
pub fn clipboard_get(id: String, state: State<'_, Arc<ClipboardState>>) -> Option<ClipItem> {
    if state.is_locked() {
        return None;
    }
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
        &ClipQuery::new(kind.as_deref(), source.as_deref(), None, None, None),
        limit,
        SearchMode::Mixed,
    )
    .items
}

/// 搜索（M12.2 + M12.3）：带模式、来源过滤与可恢复错误（非法正则 → `error` 非空、`items` 为空数组）。
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn clipboard_search_mode(
    query: String,
    kind: Option<String>,
    source: Option<String>,
    pinned: Option<bool>,
    tag: Option<String>,
    collection: Option<i64>,
    limit: Option<i64>,
    mode: Option<String>,
    state: State<'_, Arc<ClipboardState>>,
) -> ClipSearchResult {
    let mode = SearchMode::parse(mode.as_deref());
    search_with(
        &state,
        &query,
        &ClipQuery::new(
            kind.as_deref(),
            source.as_deref(),
            pinned,
            tag.as_deref(),
            collection,
        ),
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
    filter: &ClipQuery,
    limit: Option<i64>,
    mode: SearchMode,
) -> ClipSearchResult {
    let limit = clamp_search_limit(limit);
    if limit <= 0 || state.is_locked() {
        return ClipSearchResult::ok(Vec::new(), mode.as_str());
    }
    let Some(store) = state.store.as_ref() else {
        return ClipSearchResult::failed("历史暂不可用", mode.as_str());
    };
    let clipboard = state.settings.current().clipboard;
    let sort = yilan_core::clipboard::ClipSortMode::parse(Some(&clipboard.sort_mode));
    let pin_to = yilan_core::clipboard::ClipPinTo::parse(Some(&clipboard.pin_to));
    let list = |limit: i64| {
        store.list_sorted(
            filter.kind,
            filter.source.as_deref(),
            filter.pinned,
            filter.tag.as_deref(),
            filter.collection,
            sort,
            pin_to,
            limit,
            0,
        )
    };
    if query.trim().is_empty() {
        let items = list(limit)
            .map(|rows| rows.iter().map(|row| state.item(row)).collect())
            .unwrap_or_default();
        return ClipSearchResult::ok(items, mode.as_str());
    }

    // 精确 / 模糊用 LIKE 预筛；正则（含混合）并上最近 500 条，否则正则命中的条目会被 LIKE 筛掉。
    // 预筛与候选并集都带 pinned / tag / collection 条件（M12.5）。
    let mut candidates = match store.search_candidates(
        query,
        filter.kind,
        filter.source.as_deref(),
        filter.pinned,
        filter.tag.as_deref(),
        filter.collection,
        SEARCH_CANDIDATES,
    ) {
        Ok(rows) => rows,
        Err(err) => {
            eprintln!("yilan: 搜索预筛失败，退回全量 {err}");
            list(SEARCH_CANDIDATES).unwrap_or_default()
        }
    };
    if matches!(mode, SearchMode::Regex | SearchMode::Mixed) {
        let recent = list(SEARCH_CANDIDATES).unwrap_or_default();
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
            let mut items = Vec::with_capacity(rows.len());
            let mut highlights = Vec::new();
            for row in &rows {
                let mut item = state.item(row);
                // 敏感条目不产正文片段 / 高亮范围（preview 已由 state.item 掩码）。
                if row.is_secret {
                    item.ranges = Vec::new();
                    items.push(item);
                    continue;
                }
                let ranges = yilan_core::clipboard::highlight_ranges(query, mode, &row.preview);
                if !ranges.is_empty() {
                    highlights.push(yilan_core::clipboard::ClipHighlight {
                        id: item.id.clone(),
                        ranges: ranges.clone(),
                    });
                }
                item.ranges = ranges;
                items.push(item);
            }
            let mut result = ClipSearchResult::ok(items, mode.as_str());
            result.highlights = highlights;
            result
        }
        Err(err) => ClipSearchResult::failed(err.message(), mode.as_str()),
    }
}

/// 单条删除 = 软删进最近删除（M12.7 起与批量删除同口径，7 天内可恢复；图片文件保留）。
#[tauri::command]
pub fn clipboard_delete(id: String, app: AppHandle, state: State<'_, Arc<ClipboardState>>) -> bool {
    let Some(store) = state.store.as_ref() else {
        return false;
    };
    match store.soft_delete(&[id], now_secs()) {
        Ok(rows) if !rows.is_empty() => {
            emit_changed(&app, reason::DELETED, count_of(&state));
            true
        }
        Ok(_) => false,
        Err(err) => {
            eprintln!("yilan: 删除失败 {err}");
            false
        }
    }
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
    let rows = match store.clear(keep_pinned.unwrap_or(false), now_secs()) {
        Ok(rows) => rows,
        Err(err) => {
            eprintln!("yilan: 清空失败 {err}");
            return 0;
        }
    };
    let count = rows.len() as u32;
    // 软删：图片文件保留在最近删除里，等物理清空时再回收。
    emit_changed(&app, reason::CLEARED, count_of(&state));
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
    if state.is_locked() {
        return ClipPasteResult::new(PasteOutcome::Failed, "已锁定，请先解锁", None);
    }
    let result = paste::paste(&app, &state, &id, &mode, plain_text.unwrap_or(false));
    deliver_clipboard_action(&app, &result);
    result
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

/// 粘贴任意文本（渲染后的片段 / 占位符填写结果）：写剪贴板并按 mode 粘贴或仅复制。
#[tauri::command]
pub fn clipboard_paste_text(
    text: String,
    mode: String,
    app: AppHandle,
    state: State<'_, Arc<ClipboardState>>,
) -> ClipPasteResult {
    if state.is_locked() {
        return ClipPasteResult::new(PasteOutcome::Failed, "已锁定，请先解锁", None);
    }
    let result = paste::paste_text(&app, &state, &text, &mode);
    deliver_clipboard_action(&app, &result);
    result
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
    // 加密与口令绑定：有口令时关掉 lockEnabled 会留下「已加密却按未锁启动」的矛盾状态，
    // 必须走 clipboard_lock_clear_passcode（验口令后解密）。
    let has_passcode = state.lock.has_passcode();
    if has_passcode && !incoming.lock_enabled {
        incoming.lock_enabled = true;
    }
    // 暂停状态只由 clipboard_set_paused 管理，设置写入不误清。
    incoming.paused = current.paused;
    incoming.paused_until = current.paused_until;
    let hotkey_changed = current.hotkey != incoming.hotkey;
    let saved = state.settings.update_clipboard(incoming);
    if hotkey_changed {
        // 先注销上一轮自己注册的键，再按新设置注册（M12.7）。
        let _ = super::hotkey::apply(&app, state.inner());
    }
    emit_status(&app, &state);
    saved
}

/// 敏感标记（M16.4 · G8）：返回掩码后的条目；重复标记幂等。
#[tauri::command]
pub fn clipboard_set_secret(
    id: String,
    secret: bool,
    app: AppHandle,
    state: State<'_, Arc<ClipboardState>>,
) -> Option<ClipItem> {
    if state.is_locked() {
        return None;
    }
    let store = state.store.as_ref()?;
    let row = match store.set_secret(&id, secret) {
        Ok(row) => row,
        Err(err) => {
            eprintln!("yilan: 敏感标记失败 {err}");
            None
        }
    }?;
    emit_changed(&app, reason::SECRET, store.count().unwrap_or(0));
    Some(state.item(&row))
}

/// 显式「显示」敏感条目：只在用户点击后返回原文（UI 30s 后回掩码）。
#[tauri::command]
pub fn clipboard_reveal_secret(
    id: String,
    state: State<'_, Arc<ClipboardState>>,
) -> Option<ClipItem> {
    if state.is_locked() {
        return None;
    }
    let store = state.store.as_ref()?;
    let row = store.get(&id).ok().flatten()?;
    Some(state.item_unmasked(&row))
}

// ---- M16.4 · G9 阶段 A：口令锁屏 ----

/// 锁状态（顺带结算自动锁）；面板挂载 / 轮询调用。
#[tauri::command]
pub fn clipboard_lock_status(state: State<'_, Arc<ClipboardState>>) -> ClipLockStatus {
    state.lock_status()
}

/// 设置 / 修改口令：已有口令必须先给 current（走同一退避闸门）。
#[tauri::command]
pub fn clipboard_lock_set_passcode(
    current: String,
    passcode: String,
    state: State<'_, Arc<ClipboardState>>,
) -> ClipLockResult {
    super::cipher::set_passcode(&state, &current, &passcode, now_secs())
}

/// 清除口令：验当前口令成功后删 verifier、解锁，并把 lockEnabled 关掉。
#[tauri::command]
pub fn clipboard_lock_clear_passcode(
    current: String,
    state: State<'_, Arc<ClipboardState>>,
) -> ClipLockResult {
    super::cipher::clear_passcode(&state, &current, now_secs())
}

/// 立即锁定（仅 lockEnabled && 已设口令时生效）。
#[tauri::command]
pub fn clipboard_lock(state: State<'_, Arc<ClipboardState>>) -> ClipLockStatus {
    let clipboard = state.settings.current().clipboard;
    let encrypted = state
        .store
        .as_ref()
        .is_some_and(|store| store.is_encrypted());
    state.lock.lock_now(
        clipboard.lock_enabled || encrypted,
        clipboard.lock_timeout_secs,
        now_secs(),
    );
    // lock_status 负责锁定后丢弃连接与 key（checkpoint 后关闭）。
    state.lock_status()
}

/// 解锁：错误口令走退避（LockGate），正确才置锁为 false。
#[tauri::command]
pub fn clipboard_lock_unlock(
    passcode: String,
    state: State<'_, Arc<ClipboardState>>,
) -> ClipLockResult {
    super::cipher::unlock(&state, &passcode, now_secs())
}

/// 用户活动：未锁时刷新 last_activity（前端事件节流后调用）。
#[tauri::command]
pub fn clipboard_lock_touch(state: State<'_, Arc<ClipboardState>>) -> ClipLockStatus {
    state.lock.touch(now_secs());
    state.lock_status()
}

#[tauri::command]
pub fn clipboard_thumbnail(id: String, state: State<'_, Arc<ClipboardState>>) -> Option<String> {
    if state.is_locked() {
        return None;
    }
    let store = state.store.as_ref()?;
    let row = store.get(&id).ok().flatten()?;
    let file = row.image_file.as_deref()?;
    let dir = state.images_dir.as_deref()?;
    let original = dir.join(file);
    let thumb = dir.join(format!("{}_thumb.png", row.content_hash));
    match state.image_key() {
        // 加密库：解密后以 data URI 下发缩略图，磁盘上不出现明文。
        Some(key) => images::thumbnail_data_uri(&original, &thumb, &key),
        None => {
            if !images::ensure_thumbnail(&original, &thumb, None) {
                return None;
            }
            Some(thumb.to_string_lossy().into_owned())
        }
    }
}

/// 图片另存（M16.2 · G7）：把条目原图复制到用户选定目录，重名追加 -2…，不覆盖。
/// 加密库：先解密到 0600 临时文件再交给 core 的命名 / 去重逻辑，落盘后立即删临时文件。
#[tauri::command]
pub fn clipboard_image_save(
    id: String,
    dir: String,
    state: State<'_, Arc<ClipboardState>>,
) -> Result<String, String> {
    let store = state
        .store
        .as_ref()
        .ok_or_else(|| "历史暂不可用".to_string())?;
    let row = store
        .get(&id)
        .map_err(|err| format!("读取条目失败：{err}"))?
        .ok_or_else(|| "找不到该条目".to_string())?;
    if let (Some(key), Some(file)) = (state.image_key(), row.image_file.as_deref()) {
        if row.kind == yilan_core::clipboard::ClipKind::Image {
            let original = state
                .absolute_image(Some(file))
                .map(std::path::PathBuf::from)
                .ok_or_else(|| "原图文件不存在".to_string())?;
            let bytes = images::read_plain(&original, Some(&key))?;
            let extension = std::path::Path::new(file)
                .extension()
                .and_then(|value| value.to_str())
                .unwrap_or("png");
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|value| value.as_nanos())
                .unwrap_or(0);
            let temp = std::env::temp_dir().join(format!(
                "yilan-clip-{}-{nanos}.{extension}",
                row.content_hash
            ));
            write_private_temp(&temp, &bytes)?;
            let saved = yilan_core::clipboard::save_image_copy(
                row.kind,
                Some(&temp),
                std::path::Path::new(&dir),
                &row.content_hash,
            );
            let _ = std::fs::remove_file(&temp);
            return saved;
        }
    }
    let source = state
        .absolute_image(row.image_file.as_deref())
        .map(std::path::PathBuf::from);
    yilan_core::clipboard::save_image_copy(
        row.kind,
        source.as_deref(),
        std::path::Path::new(&dir),
        &row.content_hash,
    )
}

/// 0600 临时明文文件（仅另存 / OCR 这类必须给路径的既有接口用，调用后立刻删除）。
fn write_private_temp(path: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .open(path)
        .map_err(|err| format!("写入临时文件失败：{err}"))?;
    file.write_all(bytes)
        .and_then(|_| file.sync_all())
        .map_err(|err| format!("写入临时文件失败：{err}"))
}

/// 导出整库：默认 `~/Downloads/yilan-clipboard/yilan-clipboard-<stamp>/`，返回包目录路径。
#[tauri::command]
pub fn clipboard_export(
    target_dir: Option<String>,
    include_secret: Option<bool>,
    state: State<'_, Arc<ClipboardState>>,
) -> ClipExportResult {
    if state.is_locked() {
        return ClipExportResult::failed("已锁定，请先解锁");
    }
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
    let image_key = state.image_key();
    let env = BackupEnv {
        store,
        images_dir: state.images_dir.as_deref(),
        db_path: db_path.as_deref(),
        image_key: image_key.as_ref(),
    };
    backup::export(&env, &parent, now_secs(), include_secret.unwrap_or(false))
}

/// 导入预检：只读清单，给用户确认「哪个包 / 多少条 / 备份落哪」。
#[tauri::command]
pub fn clipboard_import_preview(
    dir: Option<String>,
    state: State<'_, Arc<ClipboardState>>,
) -> ClipImportPreview {
    if state.is_locked() {
        return ClipImportPreview::failed("已锁定，请先解锁");
    }
    let Some(store) = state.store.as_ref() else {
        return ClipImportPreview::failed("历史暂不可用");
    };
    let db_path = yilan_platform::paths::clipboard_db_path();
    let image_key = state.image_key();
    let env = BackupEnv {
        store,
        images_dir: state.images_dir.as_deref(),
        db_path: db_path.as_deref(),
        image_key: image_key.as_ref(),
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
    if state.is_locked() {
        return ClipImportResult::failed("已锁定，请先解锁", "", None);
    }
    let Some(store) = state.store.as_ref() else {
        return ClipImportResult::failed("历史暂不可用", "", None);
    };
    let target = match backup::resolve_bundle_dir(explicit_dir(dir)) {
        Ok(path) => path,
        Err(message) => return ClipImportResult::failed(message, "", None),
    };
    let db_path = yilan_platform::paths::clipboard_db_path();
    let image_key = state.image_key();
    let env = BackupEnv {
        store,
        images_dir: state.images_dir.as_deref(),
        db_path: db_path.as_deref(),
        image_key: image_key.as_ref(),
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

// ---- M12.5 标签 / 集合 ----

/// 标签聚合（带未删除条目数），给筛选芯片与整理弹层用。
#[tauri::command]
pub fn clipboard_tags(state: State<'_, Arc<ClipboardState>>) -> Vec<ClipTag> {
    state
        .store
        .as_ref()
        .and_then(|store| store.tag_facets().ok())
        .unwrap_or_default()
}

#[tauri::command]
pub fn clipboard_collections(state: State<'_, Arc<ClipboardState>>) -> Vec<ClipCollection> {
    state
        .store
        .as_ref()
        .and_then(|store| store.collections().ok())
        .unwrap_or_default()
}

/// 新建（id 不传）或改名集合；重名 / 非法名返回 null（命令层降级）。
#[tauri::command]
pub fn clipboard_collection_save(
    id: Option<i64>,
    name: String,
    app: AppHandle,
    state: State<'_, Arc<ClipboardState>>,
) -> Option<ClipCollection> {
    let store = state.store.as_ref()?;
    match store.save_collection(id, &name, now_secs()) {
        Ok(Some(collection)) => {
            emit_changed(&app, reason::ORGANIZED, count_of(&state));
            Some(collection)
        }
        Ok(None) => None,
        Err(err) => {
            eprintln!("yilan: 集合保存失败（可能重名）{err}");
            None
        }
    }
}

/// 删除集合只删集合与关联，不删条目。
#[tauri::command]
pub fn clipboard_collection_delete(
    id: i64,
    app: AppHandle,
    state: State<'_, Arc<ClipboardState>>,
) -> bool {
    let Some(store) = state.store.as_ref() else {
        return false;
    };
    match store.delete_collection(id) {
        Ok(true) => {
            emit_changed(&app, reason::ORGANIZED, count_of(&state));
            true
        }
        Ok(false) => false,
        Err(err) => {
            eprintln!("yilan: 删除集合失败 {err}");
            false
        }
    }
}

/// 整组替换条目标签（归一 + 去重在 core 的 normalize_tags 里做）。
#[tauri::command]
pub fn clipboard_set_tags(
    id: String,
    tags: Vec<String>,
    app: AppHandle,
    state: State<'_, Arc<ClipboardState>>,
) -> Option<ClipItem> {
    let store = state.store.as_ref()?;
    match store.set_tags(&id, &tags) {
        Ok(Some(row)) => {
            emit_changed(&app, reason::ORGANIZED, count_of(&state));
            Some(state.item(&row))
        }
        Ok(None) => None,
        Err(err) => {
            eprintln!("yilan: 保存标签失败 {err}");
            None
        }
    }
}

/// 整组替换条目所属集合。
#[tauri::command]
pub fn clipboard_set_collections(
    id: String,
    collection_ids: Vec<i64>,
    app: AppHandle,
    state: State<'_, Arc<ClipboardState>>,
) -> Option<ClipItem> {
    let store = state.store.as_ref()?;
    match store.set_collections(&id, &collection_ids, now_secs()) {
        Ok(Some(row)) => {
            emit_changed(&app, reason::ORGANIZED, count_of(&state));
            Some(state.item(&row))
        }
        Ok(None) => None,
        Err(err) => {
            eprintln!("yilan: 保存集合失败 {err}");
            None
        }
    }
}

// ---- M12.7 编辑 / 排序 / 批量 / 最近删除 ----

/// 编辑文本条目正文：重算 hash / preview，hash 变化时丢弃不再匹配的富格式。
#[tauri::command]
pub fn clipboard_edit_text(
    id: String,
    text: String,
    app: AppHandle,
    state: State<'_, Arc<ClipboardState>>,
) -> ClipEditResult {
    let Some(store) = state.store.as_ref() else {
        return ClipEditResult::failed("历史暂不可用");
    };
    let outcome = match store.edit_text(&id, &text, now_secs()) {
        Ok(outcome) => outcome,
        Err(err) => {
            eprintln!("yilan: 编辑保存失败 {err}");
            return ClipEditResult::failed("保存失败");
        }
    };
    match outcome {
        EditOutcome::Edited(row) => {
            let item = state.item(row.as_ref());
            emit_changed(&app, reason::EDITED, count_of(&state));
            ClipEditResult::ok(item, "已保存")
        }
        EditOutcome::NotFound => ClipEditResult::failed("条目已不存在"),
        EditOutcome::NotText => ClipEditResult::failed("仅文本条目可编辑"),
        EditOutcome::Empty => ClipEditResult::failed("正文不能为空"),
        EditOutcome::Duplicate => ClipEditResult::failed("已存在相同内容的条目"),
    }
}

/// 拖拽排序：按给定 id 顺序写 sort_order；返回是否落库成功。
#[tauri::command]
pub fn clipboard_reorder(
    ids: Vec<String>,
    app: AppHandle,
    state: State<'_, Arc<ClipboardState>>,
) -> bool {
    let Some(store) = state.store.as_ref() else {
        return false;
    };
    match store.reorder(&ids) {
        Ok(_) => {
            emit_changed(&app, reason::REORDERED, count_of(&state));
            true
        }
        Err(err) => {
            eprintln!("yilan: 排序保存失败 {err}");
            false
        }
    }
}

/// 批量软删（进最近删除，7 天内可恢复）；返回实际删除条数。
#[tauri::command]
pub fn clipboard_delete_many(
    ids: Vec<String>,
    app: AppHandle,
    state: State<'_, Arc<ClipboardState>>,
) -> u32 {
    let Some(store) = state.store.as_ref() else {
        return 0;
    };
    match store.soft_delete(&ids, now_secs()) {
        Ok(rows) => {
            let count = rows.len() as u32;
            if count > 0 {
                emit_changed(&app, reason::DELETED, count_of(&state));
            }
            count
        }
        Err(err) => {
            eprintln!("yilan: 批量删除失败 {err}");
            0
        }
    }
}

#[tauri::command]
pub fn clipboard_set_pinned_many(
    ids: Vec<String>,
    pinned: bool,
    app: AppHandle,
    state: State<'_, Arc<ClipboardState>>,
) -> u32 {
    let Some(store) = state.store.as_ref() else {
        return 0;
    };
    match store.set_pinned_many(&ids, pinned, now_secs()) {
        Ok(changed) => {
            if changed > 0 {
                emit_changed(&app, reason::PINNED, count_of(&state));
            }
            changed as u32
        }
        Err(err) => {
            eprintln!("yilan: 批量收藏失败 {err}");
            0
        }
    }
}

/// 最近删除列表（deleted_at 倒序）。
#[tauri::command]
pub fn clipboard_trash(limit: Option<i64>, state: State<'_, Arc<ClipboardState>>) -> Vec<ClipItem> {
    let limit = limit.unwrap_or(100).clamp(1, 500);
    let Some(store) = state.store.as_ref() else {
        return Vec::new();
    };
    match store.trash_rows(limit) {
        Ok(rows) => rows.iter().map(|row| state.item(row)).collect(),
        Err(err) => {
            eprintln!("yilan: 最近删除查询失败 {err}");
            Vec::new()
        }
    }
}

#[tauri::command]
pub fn clipboard_restore(
    ids: Vec<String>,
    app: AppHandle,
    state: State<'_, Arc<ClipboardState>>,
) -> u32 {
    let Some(store) = state.store.as_ref() else {
        return 0;
    };
    match store.restore(&ids) {
        Ok(changed) => {
            if changed > 0 {
                emit_changed(&app, reason::RESTORED, count_of(&state));
            }
            changed as u32
        }
        Err(err) => {
            eprintln!("yilan: 恢复失败 {err}");
            0
        }
    }
}

/// 物理清空最近删除并回收图片文件（UI 必须先确认）。
#[tauri::command]
pub fn clipboard_purge_trash(app: AppHandle, state: State<'_, Arc<ClipboardState>>) -> u32 {
    let Some(store) = state.store.as_ref() else {
        return 0;
    };
    match store.purge_trash(None) {
        Ok(rows) => {
            let count = rows.len() as u32;
            super::reclaim_rows(&state, &rows);
            if count > 0 {
                emit_changed(&app, reason::CLEARED, count_of(&state));
            }
            count
        }
        Err(err) => {
            eprintln!("yilan: 清空最近删除失败 {err}");
            0
        }
    }
}

// ---- M12.6 片段与模板 ----

#[tauri::command]
pub fn clipboard_snippets(state: State<'_, Arc<ClipboardState>>) -> Vec<ClipSnippet> {
    state
        .store
        .as_ref()
        .and_then(|store| store.snippets().ok())
        .unwrap_or_default()
}

/// 保存片段：id 为 null 新建，否则更新；名称 / 正文非法返回 null。
#[tauri::command]
pub fn clipboard_snippet_save(
    input: ClipSnippetInput,
    app: AppHandle,
    state: State<'_, Arc<ClipboardState>>,
) -> Option<ClipSnippet> {
    let store = state.store.as_ref()?;
    match store.snippet_save(&input, now_secs()) {
        Ok(saved) => {
            if saved.is_some() {
                emit_changed(&app, reason::SNIPPETS, count_of(&state));
            }
            saved
        }
        Err(err) => {
            eprintln!("yilan: 片段保存失败 {err}");
            None
        }
    }
}

#[tauri::command]
pub fn clipboard_snippet_delete(
    id: String,
    app: AppHandle,
    state: State<'_, Arc<ClipboardState>>,
) -> bool {
    let Some(store) = state.store.as_ref() else {
        return false;
    };
    match store.snippet_delete(&id) {
        Ok(true) => {
            emit_changed(&app, reason::SNIPPETS, count_of(&state));
            true
        }
        Ok(false) => false,
        Err(err) => {
            eprintln!("yilan: 片段删除失败 {err}");
            false
        }
    }
}

/// 用当前时间 + 本地时区渲染占位符，供片段编辑器预览。
#[tauri::command]
pub fn clipboard_template_render(body: String) -> String {
    let offset = yilan_platform::clock::utc_offset_secs()
        .clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
    render_now(&body, now_secs() as i64, offset)
}

/// 粘贴片段：先渲染占位符，再写剪贴板 / 粘贴；成功后累计使用次数。
#[tauri::command]
pub fn clipboard_snippet_paste(
    id: String,
    mode: String,
    app: AppHandle,
    state: State<'_, Arc<ClipboardState>>,
) -> ClipPasteResult {
    let Some(store) = state.store.as_ref() else {
        return ClipPasteResult::new(PasteOutcome::Failed, "历史暂不可用", state.target_bundle());
    };
    let Some(snippet) = store.snippet_get(&id).ok().flatten() else {
        return ClipPasteResult::new(PasteOutcome::Failed, "片段不存在", state.target_bundle());
    };
    let offset = yilan_platform::clock::utc_offset_secs()
        .clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
    let rendered = render_now(&snippet.body, now_secs() as i64, offset);
    let result = paste::paste_text(&app, &state, &rendered, &mode);
    if result.outcome != PasteOutcome::Failed {
        if let Err(err) = store.snippet_mark_used(&id, now_secs()) {
            eprintln!("yilan: 片段使用计数失败 {err}");
        }
        emit_changed(&app, reason::SNIPPETS, count_of(&state));
    }
    deliver_clipboard_action(&app, &result);
    result
}

/// 粘贴已渲染好的片段文本（占位符填写结果），成功后同样累计使用次数。
#[tauri::command]
pub fn clipboard_snippet_paste_text(
    id: String,
    text: String,
    mode: String,
    app: AppHandle,
    state: State<'_, Arc<ClipboardState>>,
) -> ClipPasteResult {
    let Some(store) = state.store.as_ref() else {
        return ClipPasteResult::new(PasteOutcome::Failed, "历史暂不可用", state.target_bundle());
    };
    if store.snippet_get(&id).ok().flatten().is_none() {
        return ClipPasteResult::new(PasteOutcome::Failed, "片段不存在", state.target_bundle());
    }
    let result = paste::paste_text(&app, &state, &text, &mode);
    if result.outcome != PasteOutcome::Failed {
        if let Err(err) = store.snippet_mark_used(&id, now_secs()) {
            eprintln!("yilan: 片段使用计数失败 {err}");
        }
        emit_changed(&app, reason::SNIPPETS, count_of(&state));
    }
    deliver_clipboard_action(&app, &result);
    result
}

/// 剪贴板动作成功时的通知文案；Failed 不投递（在失败路径上不产生声音 / 触觉）。
fn clipboard_action_notice(result: &ClipPasteResult) -> Option<(&'static str, &str)> {
    if result.outcome == PasteOutcome::Failed {
        return None;
    }
    Some(("剪贴板动作", result.message.as_str()))
}

/// 粘贴 / 片段粘贴成功后投递 `clipboardAction`（默认关闭）：偏好 / 计划 / 节流复用通知层。
fn deliver_clipboard_action(app: &AppHandle, result: &ClipPasteResult) {
    let Some((title, body)) = clipboard_action_notice(result) else {
        return;
    };
    let _ = crate::notify::deliver::deliver_event(
        app,
        yilan_core::settings2::notify::NotificationEvent::ClipboardAction,
        "paste",
        title,
        body,
    );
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

#[cfg(test)]
mod tests {
    use super::clipboard_action_notice;
    use yilan_core::clipboard::{ClipPasteResult, PasteOutcome};

    #[test]
    fn clipboard_action_notice_skips_failed_and_uses_success_message() {
        let failed = ClipPasteResult::new(PasteOutcome::Failed, "条目不存在", None);
        assert!(clipboard_action_notice(&failed).is_none(), "失败不投递");
        let pasted = ClipPasteResult::new(PasteOutcome::Pasted, "已粘贴", None);
        assert_eq!(
            clipboard_action_notice(&pasted),
            Some(("剪贴板动作", "已粘贴"))
        );
        let copied = ClipPasteResult::new(PasteOutcome::CopiedOnly, "已复制", None);
        assert_eq!(
            clipboard_action_notice(&copied),
            Some(("剪贴板动作", "已复制"))
        );
    }
}
