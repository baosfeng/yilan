//! 采集轮询：三档节拍、暂停、单次错误只跳过本轮。

use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager};
use yilan_core::clipboard::{
    capacity_prune_ids, capture_rich, capture_tick_ms, count_prune_ids, normalize_text,
    preview_text, sha256_hex, should_poll_capture, summarize_files, truncate_paths, CapacityEntry,
    ClipDraft, ClipItem, ClipKind, ClipRow, MAX_FILE_PATHS, ON_DEMAND_TICK_MS, TEXT_MAX_BYTES,
};
use yilan_platform::clipboard::ClipboardContent;

use super::{delete_rows, emit_changed, images, linkpreview, now_secs, ocr, ClipboardState};

/// 采集启动：单次错误只跳过本轮，线程不退出。
pub fn start(app: AppHandle, state: Arc<ClipboardState>) {
    thread::spawn(move || run(app, state));
}

/// 最近一次已见 / 已采集的剪贴板 change_count：轮询线程与「面板打开」按需触发共用。
/// 按需模式启动时置哨兵 `i64::MIN`，保证首次打开面板会采到启动前已在剪贴板里的内容。
static LAST_SEEN_COUNT: AtomicI64 = AtomicI64::new(i64::MIN);

fn run(app: AppHandle, state: Arc<ClipboardState>) {
    state
        .running
        .store(true, std::sync::atomic::Ordering::Relaxed);
    if should_poll_capture(&state.clip_settings().capture_mode) {
        // 轮询模式沿用既有行为：启动时把当前 change_count 当已见，只采之后的变化。
        let count = state.port.change_count().unwrap_or(-1);
        LAST_SEEN_COUNT.store(count, Ordering::Relaxed);
    } else {
        // 按需模式：哨兵保证首次打开面板会采到启动前已在剪贴板里的内容。
        LAST_SEEN_COUNT.store(i64::MIN, Ordering::Relaxed);
    }
    let mut last_capacity = Instant::now() - Duration::from_secs(60);
    loop {
        let settings = state.clip_settings();
        // 锁定态已丢弃数据库连接与 key：不采集（解锁后按 change_count 重试本轮）。
        if state.is_locked() {
            thread::sleep(Duration::from_millis(500));
            continue;
        }
        if settings.is_paused(now_secs()) {
            thread::sleep(Duration::from_millis(500));
            continue;
        }

        if should_poll_capture(&settings.capture_mode) {
            match state.port.change_count() {
                Some(count) => {
                    state
                        .clipboard_ok
                        .store(true, std::sync::atomic::Ordering::Relaxed);
                    if count != LAST_SEEN_COUNT.load(Ordering::Relaxed) {
                        LAST_SEEN_COUNT.store(count, Ordering::Relaxed);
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

            let interval = capture_tick_ms(
                &settings.capture_mode,
                state.port.idle_seconds(),
                state.port.is_app_frontmost(),
            );
            thread::sleep(Duration::from_millis(interval));
        } else {
            // 按需：不读 change_count、不读剪贴板；低频巡检暂停 / 设置切换。
            if last_capacity.elapsed() >= Duration::from_secs(60) {
                prune_capacity(&app, &state);
                last_capacity = Instant::now();
            }
            thread::sleep(Duration::from_millis(ON_DEMAND_TICK_MS));
        }
    }
}

/// 按需模式下面板打开是否采集：仅 on_demand、未暂停、change_count 变化（或首次哨兵）才采。
fn should_capture_on_demand(
    capture_mode: &str,
    paused: bool,
    current: Option<i64>,
    last_seen: i64,
) -> bool {
    !should_poll_capture(capture_mode)
        && !paused
        && matches!(current, Some(count) if count != last_seen)
}

/// 面板打开（show / show_from_hotkey 成功）后的按需采集入口。
///
/// 仅 `capture_mode == "on_demand"` 生效：暂停中，或 change_count 与上次已见相同（内容未变）时跳过，
/// 避免每次开面板都把同一条重新 upsert（copy_count 虚增）。手动 `clipboard_capture_now` 不受此限。
pub fn capture_on_panel_open(app: &AppHandle) {
    let Some(state) = app.try_state::<Arc<ClipboardState>>() else {
        return;
    };
    let settings = state.clip_settings();
    if should_poll_capture(&settings.capture_mode) {
        return;
    }
    let paused = settings.is_paused(now_secs());
    if paused || state.is_locked() {
        return;
    }
    let current = state.port.change_count();
    if current.is_none() {
        state
            .clipboard_ok
            .store(false, std::sync::atomic::Ordering::Relaxed);
    }
    let last_seen = LAST_SEEN_COUNT.load(Ordering::Relaxed);
    if !should_capture_on_demand(&settings.capture_mode, paused, current, last_seen) {
        return;
    }
    let Some(count) = current else {
        return;
    };
    match capture_once(app, &state) {
        Ok(item) => {
            LAST_SEEN_COUNT.store(count, Ordering::Relaxed);
            state
                .clipboard_ok
                .store(true, std::sync::atomic::Ordering::Relaxed);
            if item.is_some() {
                prune_count(app, &state);
            }
        }
        Err(err) => eprintln!("yilan: 按需采集失败（本次跳过）{err}"),
    }
}

/// 立即采集一次（手动 / 按需）；失败返回 Err 由命令层记日志。
pub fn capture_once(app: &AppHandle, state: &ClipboardState) -> Result<Option<ClipItem>, String> {
    if state.is_locked() {
        return Ok(None);
    }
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
        ClipboardContent::Text { text, rtf, html } => {
            text_draft(&text, rtf.as_deref(), html.as_deref(), source.as_ref())?
        }
        ClipboardContent::Files(paths) => file_draft(&paths, source.as_ref())?,
        ClipboardContent::Image { bytes, .. } => image_draft(state, &bytes, source.as_ref())?,
    };
    let Some(draft) = draft else {
        return Ok(None);
    };
    // 忽略正则（M16.2 · G4）：按文本正文（富文本 / HTML 派生后的纯文本即 draft.text）命中整条跳过；
    // 不回溯删除已有条目，不扫图片 / 文件。
    if draft.text.as_deref().is_some_and(|text| {
        yilan_core::clipboard::matches_ignored(text, &settings.ignored_patterns)
    }) {
        return Ok(None);
    }
    let store = state.store.as_ref().ok_or("数据库不可用")?;
    let row = store.upsert(&draft, now).map_err(|err| err.to_string())?;
    ocr::enqueue_after_capture(state, &row);
    linkpreview::enqueue_after_capture(state, &row);
    let count = store.count().unwrap_or(0);
    emit_changed(app, CHANGED_REASON_CAPTURED, count);
    Ok(Some(state.item(&row)))
}

fn text_draft(
    text: &str,
    rtf: Option<&[u8]>,
    html: Option<&[u8]>,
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
    // 富文本与纯文本同条：RTF / HTML 只留可 UTF-8 解码且不超阈值的那份。
    let rich = capture_rich(rtf, html);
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
        rtf: rich.rtf,
        html: rich.html,
        rtf_dropped: rich.dropped,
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
        rtf: None,
        html: None,
        rtf_dropped: false,
    }))
}

fn image_draft(
    state: &ClipboardState,
    bytes: &[u8],
    source: Option<&yilan_platform::clipboard::SourceApp>,
) -> Result<Option<ClipDraft>, String> {
    let dir = state.images_dir.as_deref().ok_or("图片目录不可用")?;
    let key = state.image_key();
    let Some(prepared) = images::prepare(bytes, dir, key.as_ref()) else {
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
        rtf: None,
        html: None,
        rtf_dropped: false,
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
        // 最近删除保留 7 天：到期物理删除并回收图片文件（M12.7）。
        if let Some(store) = state.store.as_ref() {
            match store.purge_trash(Some(now_secs() - yilan_store::TRASH_RETENTION_SECS)) {
                Ok(rows) if !rows.is_empty() => {
                    super::reclaim_rows(&state, &rows);
                    emit_changed(&app, CHANGED_REASON_PRUNED, store.count().unwrap_or(0));
                }
                Ok(_) => {}
                Err(err) => eprintln!("yilan: 最近删除清理失败 {err}"),
            }
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use yilan_core::clipboard::RICH_MAX_BYTES;
    use yilan_platform::clipboard::SourceApp;

    fn source() -> SourceApp {
        SourceApp {
            bundle_id: Some("com.apple.Safari".to_string()),
            name: Some("Safari".to_string()),
        }
    }

    const RTF: &str = r"{\rtf1\ansi\b 加粗\b0}";
    const HTML: &str = "<p><b>加粗</b></p>";

    #[test]
    fn rich_text_draft_keeps_plain_and_formats_together() {
        let draft = text_draft(
            "加粗",
            Some(RTF.as_bytes()),
            Some(HTML.as_bytes()),
            Some(&source()),
        )
        .unwrap()
        .expect("有正文");
        assert_eq!(draft.text.as_deref(), Some("加粗"));
        assert_eq!(draft.rtf.as_deref(), Some(RTF));
        assert_eq!(draft.html.as_deref(), Some(HTML));
        assert!(!draft.rtf_dropped);
        // 来源 App 的 bundle id 与名字一起落草稿（M12.3）
        assert_eq!(draft.source_bundle_id.as_deref(), Some("com.apple.Safari"));
        assert_eq!(draft.source_app_name.as_deref(), Some("Safari"));
    }

    #[test]
    fn plain_text_copy_records_no_formats_and_no_drop_marker() {
        let draft = text_draft("纯文本", None, None, None)
            .unwrap()
            .expect("有正文");
        assert_eq!(draft.rtf, None);
        assert_eq!(draft.html, None);
        assert!(!draft.rtf_dropped);
        assert_eq!(draft.source_bundle_id, None);
        assert_eq!(draft.source_app_name, None);
    }

    #[test]
    fn oversize_rtf_degrades_to_plain_text_with_marker() {
        let huge = format!("{{\\rtf1 {}}}", "a".repeat(RICH_MAX_BYTES));
        let draft = text_draft("长段落", Some(huge.as_bytes()), Some(HTML.as_bytes()), None)
            .unwrap()
            .expect("有正文");
        assert_eq!(draft.text.as_deref(), Some("长段落"), "纯文本照常保留");
        assert_eq!(draft.rtf, None, "超阈值 RTF 不落库");
        assert_eq!(draft.html.as_deref(), Some(HTML), "阈值内的 HTML 仍保留");
        assert!(draft.rtf_dropped, "要记录降级标记");
    }

    #[test]
    fn invalid_utf8_rtf_is_dropped_not_stored() {
        let draft = text_draft("正文", Some(&[0xff, 0xfe, 0xfd]), None, None)
            .unwrap()
            .expect("有正文");
        assert_eq!(draft.rtf, None);
        assert!(draft.rtf_dropped);
    }

    #[test]
    fn blank_text_never_becomes_an_item() {
        assert!(text_draft("   \n", Some(RTF.as_bytes()), None, None)
            .unwrap()
            .is_none());
    }

    #[test]
    fn on_demand_capture_only_runs_for_changed_clipboard() {
        assert!(
            should_capture_on_demand("on_demand", false, Some(7), i64::MIN),
            "首次打开面板采当前内容"
        );
        assert!(should_capture_on_demand("on_demand", false, Some(7), 6));
        assert!(
            !should_capture_on_demand("on_demand", false, Some(7), 7),
            "内容未变不重复采集"
        );
        assert!(
            !should_capture_on_demand("on_demand", true, Some(7), 6),
            "暂停中不采"
        );
        assert!(
            !should_capture_on_demand("polling", false, Some(7), 6),
            "轮询模式交给采集线程"
        );
        assert!(
            !should_capture_on_demand("on_demand", false, None, 6),
            "取不到 change_count 不采"
        );
    }
}
