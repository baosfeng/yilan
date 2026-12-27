//! 历史 IPC 命令（M11.5 / M14.3）：列表 / 重开继续标注 / 删除 / 复制 / Finder 显示 / 输出选项。
//!
//! 历史编辑会话复用覆盖层前端：独立小窗（`?historyEdit=<id>`），底图 = 原图、标注 = sidecar。

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
#[cfg(target_os = "macos")]
use tauri::Manager;
use tauri::{AppHandle, State};
use yilan_core::snip::beautify::OutputPreset;
use yilan_core::snip::history::{AnnotationSidecar, RectJson, SnipHistoryEntry, SIDECAR_VERSION};
use yilan_core::snip::OutputStyle;
use yilan_platform::snip::compose::Bitmap;

use super::history_store::{self, HistoryStore};
use super::{base64, export, SnipState};

/// 一次历史编辑会话（内存态）：打开时读入原图与标注，提交后产生新历史条目。
#[derive(Clone, Debug)]
pub struct HistoryEdit {
    pub id: String,
    pub width_pt: f64,
    pub height_pt: f64,
    pub scale: f64,
    pub original_png: Vec<u8>,
    pub annotations: Vec<serde_json::Value>,
    pub selection: RectJson,
}

static EDITS: OnceLock<Mutex<HashMap<String, HistoryEdit>>> = OnceLock::new();
static SERIAL: AtomicU64 = AtomicU64::new(0);

fn edits() -> &'static Mutex<HashMap<String, HistoryEdit>> {
    EDITS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or_default()
}

/// 当前设置里的 snip 段（默认值兜底）。
fn snip_settings() -> yilan_core::settings2::SnipSettings {
    crate::settings::SettingsStore::new().current().snip
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryView {
    #[serde(flatten)]
    pub entry: SnipHistoryEntry,
    /// 成品文件是否还在（被用户移走 / 删除时为 false）。
    pub exists: bool,
    pub original_exists: bool,
    pub sidecar_exists: bool,
    /// 缩略图 data URL；缺失 / 损坏为 None。
    pub thumb: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryListDto {
    pub entries: Vec<HistoryView>,
    pub total: usize,
    pub limit: usize,
    pub dir: String,
}

pub fn build_view(store: &HistoryStore, entry: SnipHistoryEntry) -> HistoryView {
    let exists = Path::new(&entry.output_path).is_file();
    let original_exists = store
        .resolve(&entry.original_path)
        .map(|path| path.is_file())
        .unwrap_or(false);
    let sidecar_exists = store
        .resolve(&entry.sidecar_path)
        .map(|path| path.is_file())
        .unwrap_or(false);
    let thumb = store
        .read_asset(&entry.thumbnail_path)
        .filter(|bytes| !bytes.is_empty())
        .map(|bytes| format!("data:image/png;base64,{}", base64::encode(&bytes)));
    HistoryView {
        entry,
        exists,
        original_exists,
        sidecar_exists,
        thumb,
    }
}

/// 列表（@tauri 命令与单测共用）。
pub fn list_impl(store: &HistoryStore, limit: usize) -> HistoryListDto {
    let file = store.load();
    let entries = file
        .entries
        .into_iter()
        .map(|entry| build_view(store, entry))
        .collect::<Vec<_>>();
    HistoryListDto {
        total: entries.len(),
        entries,
        limit,
        dir: store.root().to_string_lossy().into_owned(),
    }
}

#[tauri::command]
pub fn snip_history_list() -> HistoryListDto {
    let limit = snip_settings().history_limit.clamp(1, 20) as usize;
    match history_store::store() {
        Some(store) => list_impl(&store, limit),
        None => HistoryListDto {
            entries: Vec::new(),
            total: 0,
            limit,
            dir: String::new(),
        },
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryReopenDto {
    pub session_id: String,
    pub id: String,
    pub width: f64,
    pub height: f64,
    pub scale: f64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryBackdropDto {
    pub image: String,
    pub annotations: Vec<serde_json::Value>,
    pub selection: RectJson,
    pub scale: f64,
    pub width: f64,
    pub height: f64,
    pub mode: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryCommitDto {
    pub path: String,
    pub pixel_w: u32,
    pub pixel_h: u32,
    pub scale: f64,
    pub bytes: usize,
    pub annotations: usize,
    pub history_id: String,
}

/// 读历史条目 → 原图 + sidecar → 内存会话；供 reopen / 单测复用。
pub fn load_edit(store: &HistoryStore, id: &str) -> Result<HistoryEdit, String> {
    let entry = store
        .entry(id)
        .ok_or_else(|| "历史条目不存在".to_string())?;
    let original_png = store
        .read_asset(&entry.original_path)
        .ok_or_else(|| "原图缺失，无法重新标注".to_string())?;
    let bitmap = Bitmap::from_png(&original_png).map_err(|error| error.message())?;
    let scale = if entry.scale.is_finite() && entry.scale > 0.0 {
        entry.scale
    } else {
        1.0
    };
    // sidecar 缺失 / 损坏 → 空标注容忍（原图仍可继续标注）
    let sidecar = store
        .read_asset(&entry.sidecar_path)
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .and_then(|text| AnnotationSidecar::parse_json(&text).ok())
        .unwrap_or_default();
    let base_x = if sidecar.selection.x.is_finite() {
        sidecar.selection.x
    } else {
        0.0
    };
    let base_y = if sidecar.selection.y.is_finite() {
        sidecar.selection.y
    } else {
        0.0
    };
    // 原标注用的是屏本地点：平移到「原图左上为原点」的编辑坐标。
    let rebased = sidecar.rebased(-base_x, -base_y);
    let width_pt = bitmap.width() as f64 / scale;
    let height_pt = bitmap.height() as f64 / scale;
    let selection = RectJson {
        x: 0.0,
        y: 0.0,
        w: width_pt,
        h: height_pt,
    };
    Ok(HistoryEdit {
        id: entry.id,
        width_pt,
        height_pt,
        scale,
        original_png,
        annotations: rebased.annotations,
        selection,
    })
}

#[cfg(target_os = "macos")]
fn present_window(
    app: &AppHandle,
    session_id: &str,
    id: &str,
    width: f64,
    height: f64,
    scale: f64,
) -> Result<(), String> {
    use tauri::{WebviewUrl, WebviewWindowBuilder};

    let label = format!("snip-overlay-history-{id}");
    if let Some(existing) = app.get_webview_window(&label) {
        let _ = existing.close();
    }
    let displays = yilan_platform::snip::list_displays();
    let (x, y, frame_w, frame_h) = displays
        .first()
        .map(|display| {
            (
                display.frame.x,
                display.frame.y,
                display.frame.w,
                display.frame.h,
            )
        })
        .unwrap_or((0.0, 0.0, 1440.0, 900.0));
    let width = width.clamp(120.0, frame_w.max(200.0));
    let height = height.clamp(80.0, frame_h.max(120.0));
    let left = x + ((frame_w - width) / 2.0).max(0.0);
    let top = y + ((frame_h - height) / 2.0).max(0.0);
    let url = format!("index.html?overlay={session_id}&historyEdit={id}&display=0&scale={scale}");
    let window = WebviewWindowBuilder::new(app, &label, WebviewUrl::App(url.into()))
        .title("一览历史标注")
        .position(left, top)
        .inner_size(width, height)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible_on_all_workspaces(true)
        .resizable(false)
        .focused(true)
        .build()
        .map_err(|error| format!("历史标注窗创建失败：{error}"))?;
    window
        .show()
        .map_err(|error| format!("历史标注窗显示失败：{error}"))?;
    let _ = window.set_focus();
    crate::window_focus::focus_webview(&window);
    Ok(())
}

#[cfg(target_os = "macos")]
fn close_window(app: &AppHandle, id: &str) {
    let label = format!("snip-overlay-history-{id}");
    if let Some(window) = app.get_webview_window(&label) {
        let _ = window.close();
    }
}

/// 从历史条目重开：恢复原图 + 标注，进入历史编辑会话。
#[tauri::command]
pub fn snip_history_reopen(app: AppHandle, id: String) -> Result<HistoryReopenDto, String> {
    let store = history_store::store().ok_or_else(|| "找不到配置目录".to_string())?;
    let edit = load_edit(&store, &id)?;
    let serial = SERIAL.fetch_add(1, Ordering::SeqCst);
    let session_id = format!("history-{id}-{serial}");
    let dto = HistoryReopenDto {
        session_id: session_id.clone(),
        id: edit.id.clone(),
        width: edit.width_pt,
        height: edit.height_pt,
        scale: edit.scale,
    };
    if let Ok(mut map) = edits().lock() {
        map.insert(session_id.clone(), edit);
    }
    #[cfg(target_os = "macos")]
    {
        if let Err(error) = present_window(&app, &session_id, &id, dto.width, dto.height, dto.scale)
        {
            if let Ok(mut map) = edits().lock() {
                map.remove(&session_id);
            }
            return Err(error);
        }
        Ok(dto)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (&app, &dto);
        Err("历史标注窗仅支持 macOS".to_string())
    }
}

/// 历史编辑底图 + 原标注。
#[tauri::command]
pub fn snip_history_backdrop(session_id: String) -> Result<HistoryBackdropDto, String> {
    let map = edits().lock().map_err(|_| "历史会话锁失效".to_string())?;
    let edit = map
        .get(&session_id)
        .ok_or_else(|| "历史编辑会话不存在".to_string())?;
    Ok(HistoryBackdropDto {
        image: format!(
            "data:image/png;base64,{}",
            base64::encode(&edit.original_png)
        ),
        annotations: edit.annotations.clone(),
        selection: edit.selection,
        scale: edit.scale,
        width: edit.width_pt,
        height: edit.height_pt,
        mode: "historyEdit".to_string(),
    })
}

/// 历史编辑提交：合成（当前输出预设）→ 落盘 → 产生新历史条目（旧条目保留）。
#[tauri::command]
pub fn snip_history_commit(
    app: AppHandle,
    state: State<'_, Arc<SnipState>>,
    session_id: String,
    annotations: Vec<serde_json::Value>,
    crop_png_base64: Option<String>,
) -> Result<HistoryCommitDto, String> {
    let state = state.inner().clone();
    let edit = {
        let mut map = edits().lock().map_err(|_| "历史会话锁失效".to_string())?;
        map.remove(&session_id)
            .ok_or_else(|| "历史编辑会话不存在".to_string())?
    };
    let flattened = match crop_png_base64 {
        Some(text) if !text.trim().is_empty() => base64::decode(&text)?,
        _ => return Err("缺少要保存的图像".to_string()),
    };
    let snip = snip_settings();
    let style = OutputStyle::from_parts(&snip.output_preset, &snip.output_background);
    let timestamp = now_ms();
    let exported = export::save_selection_output(
        &flattened,
        edit.scale,
        &snip,
        None,
        timestamp,
        Some(state.port.as_ref()),
    )?;
    let history_id = match history_store::store() {
        Some(store) => {
            let file = store.load();
            let id = file.next_id(timestamp, &[]);
            let sidecar = AnnotationSidecar {
                version: SIDECAR_VERSION,
                annotations: annotations.clone(),
                selection: edit.selection,
                crop: edit.selection,
                scale: edit.scale,
            };
            let entry = SnipHistoryEntry {
                id: id.clone(),
                created_at: timestamp,
                width: edit.width_pt,
                height: edit.height_pt,
                pixel_width: exported.pixel_w,
                pixel_height: exported.pixel_h,
                original_path: HistoryStore::rel_original(&id),
                output_path: exported.path.to_string_lossy().into_owned(),
                thumbnail_path: HistoryStore::rel_thumbnail(&id),
                sidecar_path: HistoryStore::rel_sidecar(&id),
                selection: edit.selection,
                crop: edit.selection,
                scale: edit.scale,
                display_id: 0,
                mode: "historyEdit".to_string(),
                format: export::format_label(yilan_core::snip::SnipFormat::from_path(
                    &exported.path.to_string_lossy(),
                ))
                .to_string(),
                preset: style.preset.slug().to_string(),
                annotation_count: annotations.len(),
            };
            if let Err(error) = sidecar.to_json_pretty().and_then(|json| {
                store.push_with_assets(
                    entry,
                    &edit.original_png,
                    &json,
                    snip.history_limit.clamp(1, 20) as usize,
                )
            }) {
                eprintln!("yilan: 写历史失败（不影响保存）：{error}");
            }
            id
        }
        None => String::new(),
    };
    #[cfg(target_os = "macos")]
    close_window(&app, &edit.id);
    #[cfg(not(target_os = "macos"))]
    let _ = &app;
    // 保存成功后再投递；上面的 `?` 失败路径不会走到这里。
    super::commands::notify_snip_captured(&app, &exported.path);
    Ok(HistoryCommitDto {
        path: exported.path.to_string_lossy().into_owned(),
        pixel_w: exported.pixel_w,
        pixel_h: exported.pixel_h,
        scale: exported.scale,
        bytes: exported.bytes,
        annotations: annotations.len(),
        history_id,
    })
}

/// 取消历史编辑：关闭小窗并丢弃会话（不改旧条目）。
#[tauri::command]
pub fn snip_history_cancel(app: AppHandle, session_id: String) -> bool {
    let edit = edits()
        .lock()
        .ok()
        .and_then(|mut map| map.remove(&session_id));
    if let Some(edit) = &edit {
        #[cfg(target_os = "macos")]
        close_window(&app, &edit.id);
        #[cfg(not(target_os = "macos"))]
        let _ = (&app, edit);
    }
    edit.is_some()
}

/// 删除历史条目（只删 snips/ 内资产与清单项，不删用户成品）。
#[tauri::command]
pub fn snip_history_remove(id: String) -> bool {
    history_store::store()
        .map(|store| store.remove_entry(&id))
        .unwrap_or(false)
}

/// 复制成品图到剪贴板。
#[tauri::command]
pub fn snip_history_copy(state: State<'_, Arc<SnipState>>, id: String) -> bool {
    let Some(store) = history_store::store() else {
        return false;
    };
    let Some(entry) = store.entry(&id) else {
        return false;
    };
    let Ok(bytes) = std::fs::read(&entry.output_path) else {
        return false;
    };
    let uti = if entry.format == "jpeg" || entry.format == "jpg" {
        export::JPEG_UTI
    } else {
        export::PNG_UTI
    };
    state.port.write_image(&bytes, uti).is_ok()
}

/// 在 Finder 显示成品。
#[tauri::command]
pub fn snip_history_reveal(id: String) -> bool {
    let Some(store) = history_store::store() else {
        return false;
    };
    let Some(entry) = store.entry(&id) else {
        return false;
    };
    crate::clipboard::backup::reveal(Path::new(&entry.output_path))
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OutputPresetDto {
    pub slug: String,
    pub label: String,
    pub description: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OutputOptionsDto {
    pub presets: Vec<OutputPresetDto>,
    pub default_preset: String,
    pub background: String,
}

/// 覆盖层 / 设置页的输出预设选项。
#[tauri::command]
pub fn snip_output_options() -> OutputOptionsDto {
    let snip = snip_settings();
    OutputOptionsDto {
        presets: OutputPreset::ALL
            .iter()
            .map(|preset| OutputPresetDto {
                slug: preset.slug().to_string(),
                label: preset.label().to_string(),
                description: preset.description().to_string(),
            })
            .collect(),
        default_preset: snip.output_preset,
        background: snip.output_background,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snip::history_store::tests_support::{sample_entry, temp_store, test_png};

    #[test]
    fn reopen_round_trip_restores_original_annotations_and_selection() {
        let store = temp_store("reopen");
        let image = test_png(40, 30);
        let entry = sample_entry(
            "100-1",
            100,
            RectJson {
                x: 10.0,
                y: 20.0,
                w: 20.0,
                h: 15.0,
            },
        );
        let sidecar = AnnotationSidecar {
            version: SIDECAR_VERSION,
            annotations: vec![serde_json::json!({
                "id": 7, "kind": "rectangle",
                "start": { "x": 12.0, "y": 26.0 }, "end": { "x": 22.0, "y": 31.0 },
                "points": [], "text": "", "rotation": 0.0,
                "style": { "color": "#FF3B30" }, "z": 1
            })],
            selection: RectJson {
                x: 10.0,
                y: 20.0,
                w: 20.0,
                h: 15.0,
            },
            crop: RectJson {
                x: 10.0,
                y: 20.0,
                w: 20.0,
                h: 15.0,
            },
            scale: 2.0,
        };
        store
            .push_with_assets(entry, &image, &sidecar.to_json_pretty().unwrap(), 20)
            .expect("push");
        let edit = load_edit(&store, "100-1").expect("load edit");
        assert_eq!(edit.original_png, image);
        assert_eq!(edit.width_pt, 20.0);
        assert_eq!(edit.height_pt, 15.0);
        assert_eq!(edit.scale, 2.0);
        // 标注按选区原点回填：屏坐标 (12,26) → 编辑坐标 (2,6)
        assert_eq!(edit.annotations[0]["start"]["x"], serde_json::json!(2.0));
        assert_eq!(edit.annotations[0]["start"]["y"], serde_json::json!(6.0));
        assert_eq!(edit.annotations[0]["id"], serde_json::json!(7));
        assert_eq!(edit.selection.x, 0.0);
        assert_eq!(edit.selection.w, 20.0);
        // 删除原图后重开报中文错误（不崩溃）
        fs_remove(&store, &store.load().entries[0].original_path);
        assert!(load_edit(&store, "100-1").unwrap_err().contains("原图缺失"));
        let _ = std::fs::remove_dir_all(store.root());
    }

    #[test]
    fn reopen_tolerates_missing_or_corrupt_sidecar() {
        let store = temp_store("reopen-tolerate");
        let image = test_png(40, 30);
        let entry = sample_entry(
            "200-1",
            200,
            RectJson {
                x: 0.0,
                y: 0.0,
                w: 20.0,
                h: 15.0,
            },
        );
        let sidecar = AnnotationSidecar::default();
        store
            .push_with_assets(entry, &image, &sidecar.to_json_pretty().unwrap(), 20)
            .expect("push");
        fs_remove(&store, &store.load().entries[0].sidecar_path);
        let edit = load_edit(&store, "200-1").expect("缺 sidecar 仍可重开");
        assert!(edit.annotations.is_empty());
        let loaded = store.load();
        store
            .write_asset(&loaded.entries[0].sidecar_path, b"{broken")
            .unwrap();
        let edit = load_edit(&store, "200-1").expect("坏 sidecar 仍可重开");
        assert!(edit.annotations.is_empty());
        assert!(load_edit(&store, "nope").is_err());
        let _ = std::fs::remove_dir_all(store.root());
    }

    #[test]
    fn history_list_view_marks_missing_output_and_exposes_thumbnail() {
        let store = temp_store("list");
        let image = test_png(40, 30);
        let sidecar = AnnotationSidecar::default();
        let mut entry = sample_entry("300-1", 300, RectJson::default());
        let output =
            std::env::temp_dir().join(format!("yilan-history-view-{}.png", std::process::id()));
        std::fs::write(&output, &image).unwrap();
        entry.output_path = output.to_string_lossy().into_owned();
        store
            .push_with_assets(entry, &image, &sidecar.to_json_pretty().unwrap(), 20)
            .expect("push");
        let dto = list_impl(&store, 20);
        assert_eq!(dto.total, 1);
        assert!(dto.entries[0].exists);
        assert!(dto.entries[0].original_exists);
        assert!(dto.entries[0]
            .thumb
            .as_deref()
            .unwrap_or("")
            .starts_with("data:image/png;base64,"));
        let _ = std::fs::remove_file(&output);
        let dto = list_impl(&store, 20);
        assert!(!dto.entries[0].exists, "成品缺失应被标记");
        let _ = std::fs::remove_dir_all(store.root());
    }

    fn fs_remove(store: &HistoryStore, relative: &str) {
        let path = store.resolve(relative).expect("safe path");
        std::fs::remove_file(path).unwrap();
    }
}
