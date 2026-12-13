//! 合成粘贴与降级：无辅助功能权限时只复制并如实提示。

use std::path::PathBuf;
use std::thread;
use std::time::Duration;

use tauri::{AppHandle, Manager};
use yilan_core::clipboard::{ClipPasteResult, ClipRow, PasteOutcome};

use super::ClipboardState;

pub fn paste(
    app: &AppHandle,
    state: &ClipboardState,
    id: &str,
    mode: &str,
    plain_text: bool,
) -> ClipPasteResult {
    let Some(store) = state.store.as_ref() else {
        return failed("历史暂不可用");
    };
    let Some(row) = store.get(id).ok().flatten() else {
        return failed("条目不存在");
    };
    let target = state.target_bundle();
    if let Err(err) = write_row(state, &row, plain_text) {
        eprintln!("yilan: 写回剪贴板失败 {err}");
        return ClipPasteResult::new(PasteOutcome::Failed, err, target);
    }
    if mode == "copy" {
        return ClipPasteResult::new(PasteOutcome::CopiedOnly, "已复制", target);
    }
    if !state.port.accessibility_trusted() {
        return ClipPasteResult::new(
            PasteOutcome::CopiedOnly,
            "内容已复制，请手动粘贴（需辅助功能权限）",
            target,
        );
    }
    if let Some(window) = app.get_webview_window(crate::panel::PANEL_LABEL) {
        let _ = window.hide();
    }
    if let Some(bundle) = target.as_deref() {
        state.port.activate(bundle);
        thread::sleep(Duration::from_millis(150));
    }
    if state.port.synthesize_paste() {
        ClipPasteResult::new(PasteOutcome::Pasted, "已粘贴", target)
    } else {
        ClipPasteResult::new(PasteOutcome::CopiedOnly, "内容已复制，请手动粘贴", target)
    }
}

fn write_row(state: &ClipboardState, row: &ClipRow, plain_text: bool) -> Result<(), String> {
    if plain_text {
        if let Some(text) = row.text.as_deref() {
            return state.port.write_text(text);
        }
    }
    match row.kind {
        yilan_core::clipboard::ClipKind::Text => row
            .text
            .as_deref()
            .ok_or_else(|| "正文已丢失".to_string())
            .and_then(|text| state.port.write_text(text)),
        yilan_core::clipboard::ClipKind::Image => {
            let dir = state.images_dir.as_deref().ok_or("图片目录不可用")?;
            let file = row.image_file.as_deref().ok_or("原图已丢失")?;
            let bytes = std::fs::read(dir.join(file)).map_err(|err| format!("原图已丢失 {err}"))?;
            let extension = std::path::Path::new(file)
                .extension()
                .and_then(|value| value.to_str())
                .unwrap_or("png");
            let uti = yilan_platform::clipboard::uti_for_extension(extension);
            state.port.write_image(&bytes, uti)
        }
        yilan_core::clipboard::ClipKind::File => {
            let paths: Vec<PathBuf> = row
                .text
                .as_deref()
                .unwrap_or("")
                .lines()
                .filter(|line| !line.trim().is_empty())
                .map(PathBuf::from)
                .collect();
            if paths.is_empty() {
                return Err("路径已丢失".to_string());
            }
            state.port.write_files(&paths)
        }
    }
}

fn failed(message: &str) -> ClipPasteResult {
    ClipPasteResult::new(PasteOutcome::Failed, message, None)
}
