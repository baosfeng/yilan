//! 合成粘贴与降级：默认保留原格式，`plain_text` 走纯文本；无辅助功能权限时只复制并如实提示。

use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use tauri::AppHandle;
use yilan_core::clipboard::{is_rich, ClipPasteResult, ClipRow, PasteOutcome};
use yilan_platform::clipboard::ClipboardPort;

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
    finish(app, state, mode, target, plain_text)
}

/// 片段粘贴（M12.6）：占位符由调用方渲染成纯文本后写入，再走同一套粘贴 / 降级路径。
pub fn paste_text(
    app: &AppHandle,
    state: &ClipboardState,
    text: &str,
    mode: &str,
) -> ClipPasteResult {
    let target = state.target_bundle();
    if let Err(err) = state.port.write_text(text) {
        eprintln!("yilan: 写回剪贴板失败 {err}");
        return ClipPasteResult::new(PasteOutcome::Failed, err, target);
    }
    finish(app, state, mode, target, false)
}

/// 粘贴收尾时弹窗的处置（copy / 无辅助功能已在 `finish` 前段直接返回，不经过这里）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PopupPolicy {
    /// 默认：粘贴后收起弹窗。
    Hide,
    /// M24 · D7：`clipboard.pasteKeepOpen` 开启，保持弹窗打开；有目标 App 时还要抑制这一次失焦收起。
    KeepOpen { needs_blur_suppression: bool },
}

fn popup_policy(paste_keep_open: bool, has_target: bool) -> PopupPolicy {
    if paste_keep_open {
        PopupPolicy::KeepOpen {
            needs_blur_suppression: has_target,
        }
    } else {
        PopupPolicy::Hide
    }
}

/// 写入成功后的公共收尾：复制 / 无辅助功能降级 / 收起面板 + 激活目标 App + 合成粘贴。
fn finish(
    app: &AppHandle,
    state: &ClipboardState,
    mode: &str,
    target: Option<String>,
    plain_text: bool,
) -> ClipPasteResult {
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
    crate::panel::hide(app);
    let paste_keep_open = state.settings.current().clipboard.paste_keep_open;
    let policy = popup_policy(paste_keep_open, target.is_some());
    match policy {
        PopupPolicy::Hide => crate::clipboard::popup::hide(app),
        PopupPolicy::KeepOpen {
            needs_blur_suppression: true,
        } => crate::clipboard::popup::suppress_next_blur(),
        PopupPolicy::KeepOpen {
            needs_blur_suppression: false,
        } => {}
    }
    if let Some(bundle) = target.as_deref() {
        state.port.activate(bundle);
        thread::sleep(Duration::from_millis(150));
    }
    let pasted = state.port.synthesize_paste();
    if matches!(
        policy,
        PopupPolicy::KeepOpen {
            needs_blur_suppression: true
        }
    ) {
        crate::clipboard::popup::refocus_after_paste(app);
    }
    if pasted {
        ClipPasteResult::new(PasteOutcome::Pasted, paste_message(plain_text), target)
    } else {
        ClipPasteResult::new(PasteOutcome::CopiedOnly, "内容已复制，请手动粘贴", target)
    }
}

/// 纯文本粘贴与保留格式粘贴给不同的提示，用户能从 toast 看出走的是哪条路。
fn paste_message(plain_text: bool) -> &'static str {
    if plain_text {
        "已粘贴为纯文本"
    } else {
        "已粘贴"
    }
}

fn write_row(state: &ClipboardState, row: &ClipRow, plain_text: bool) -> Result<(), String> {
    let key = state.image_key();
    write_row_with(
        state.port.as_ref(),
        state.images_dir.as_deref(),
        key.as_ref(),
        row,
        plain_text,
    )
}

/// 写回一条到剪贴板（可单测：端口与图片目录都是入参）。
///
/// 分支口径：
/// - `plain_text = true`：一律纯文本（⇧↵ / 设置里的纯文本粘贴）；
/// - 文本条有 RTF / HTML：按原格式写回（RTF + HTML + 纯文本三类同 item）；
/// - 没有富格式（含采集时降级过）：纯文本，不假装有格式。
pub(super) fn write_row_with(
    port: &dyn ClipboardPort,
    images_dir: Option<&Path>,
    image_key: Option<&super::images::ImageKey>,
    row: &ClipRow,
    plain_text: bool,
) -> Result<(), String> {
    if plain_text {
        if let Some(text) = row.text.as_deref() {
            return port.write_text(text);
        }
    }
    match row.kind {
        yilan_core::clipboard::ClipKind::Text => {
            let text = row
                .text
                .as_deref()
                .ok_or_else(|| "正文已丢失".to_string())?;
            if is_rich(row.rtf.as_deref(), row.html.as_deref()) {
                port.write_rich(text, row.rtf.as_deref(), row.html.as_deref())
            } else {
                port.write_text(text)
            }
        }
        yilan_core::clipboard::ClipKind::Image => {
            let dir = images_dir.ok_or("图片目录不可用")?;
            let file = row.image_file.as_deref().ok_or("原图已丢失")?;
            let bytes = super::images::read_plain(&dir.join(file), image_key)?;
            let extension = Path::new(file)
                .extension()
                .and_then(|value| value.to_str())
                .unwrap_or("png");
            let uti = yilan_platform::clipboard::uti_for_extension(extension);
            port.write_image(&bytes, uti)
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
            port.write_files(&paths)
        }
    }
}

fn failed(message: &str) -> ClipPasteResult {
    ClipPasteResult::new(PasteOutcome::Failed, message, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use yilan_core::clipboard::ClipKind;
    use yilan_platform::clipboard::{ClipboardRead, SourceApp};

    /// 记录写入调用的假端口：只关心「走了哪条分支、带了什么」。
    #[derive(Default)]
    struct FakePort {
        calls: Mutex<Vec<String>>,
    }

    impl FakePort {
        fn record(&self, call: String) {
            self.calls.lock().unwrap().push(call);
        }

        fn take(&self) -> Vec<String> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl ClipboardPort for FakePort {
        fn change_count(&self) -> Option<i64> {
            None
        }
        fn read(&self, _ignored: &[String]) -> Result<ClipboardRead, String> {
            Ok(ClipboardRead::default())
        }
        fn write_text(&self, text: &str) -> Result<(), String> {
            self.record(format!("text:{text}"));
            Ok(())
        }
        fn write_rich(
            &self,
            text: &str,
            rtf: Option<&str>,
            html: Option<&str>,
        ) -> Result<(), String> {
            self.record(format!(
                "rich:{}|{}|{}",
                text,
                rtf.unwrap_or(""),
                html.unwrap_or("")
            ));
            Ok(())
        }
        fn write_image(&self, _bytes: &[u8], uti: &str) -> Result<(), String> {
            self.record(format!("image:{uti}"));
            Ok(())
        }
        fn write_files(&self, paths: &[PathBuf]) -> Result<(), String> {
            self.record(format!("files:{}", paths.len()));
            Ok(())
        }
        fn accessibility_trusted(&self) -> bool {
            true
        }
        fn synthesize_paste(&self) -> bool {
            true
        }
        fn frontmost(&self) -> Option<SourceApp> {
            None
        }
        fn activate(&self, _bundle_id: &str) -> bool {
            false
        }
        fn idle_seconds(&self) -> Option<f64> {
            None
        }
    }

    fn text_row(rtf: Option<&str>, html: Option<&str>) -> ClipRow {
        ClipRow {
            id: "id-1".to_string(),
            kind: ClipKind::Text,
            text: Some("加粗的段落".to_string()),
            preview: "加粗的段落".to_string(),
            image_file: None,
            image_width: None,
            image_height: None,
            content_hash: "h1".to_string(),
            source_bundle_id: Some("com.apple.Safari".to_string()),
            source_app_name: Some("Safari".to_string()),
            copy_count: 1,
            is_pinned: false,
            created_at: 1.0,
            pinned_at: None,
            stack_position: None,
            truncated: false,
            rtf: rtf.map(str::to_string),
            html: html.map(str::to_string),
            rtf_dropped: false,
            ocr_text: None,
            ocr_state: yilan_core::clipboard::OcrState::None,
            is_secret: false,
            sort_order: None,
            edited_at: None,
            tags: Vec::new(),
            collection_ids: Vec::new(),
        }
    }

    #[test]
    fn rich_row_writes_all_three_formats_by_default() {
        let port = FakePort::default();
        let row = text_row(Some(r"{\rtf1\b hello}"), Some("<b>hello</b>"));
        write_row_with(&port, None, None, &row, false).unwrap();
        let expected = format!("rich:加粗的段落|{}|<b>hello</b>", r"{\rtf1\b hello}");
        assert_eq!(port.take(), [expected]);
    }

    #[test]
    fn plain_text_flag_ignores_stored_formats() {
        let port = FakePort::default();
        let row = text_row(Some(r"{\rtf1\b hello}"), Some("<b>hello</b>"));
        write_row_with(&port, None, None, &row, true).unwrap();
        assert_eq!(port.take(), ["text:加粗的段落".to_string()]);
    }

    #[test]
    fn row_without_formats_pastes_as_plain_text() {
        let port = FakePort::default();
        write_row_with(&port, None, None, &text_row(None, None), false).unwrap();
        assert_eq!(port.take(), ["text:加粗的段落".to_string()]);
    }

    #[test]
    fn missing_text_is_an_error_not_a_silent_success() {
        let port = FakePort::default();
        let mut row = text_row(None, None);
        row.text = None;
        assert!(write_row_with(&port, None, None, &row, false).is_err());
        assert!(write_row_with(&port, None, None, &row, true).is_err());
        assert!(port.take().is_empty());
    }

    #[test]
    fn paste_keep_open_skips_popup_hide_and_suppresses_blur() {
        assert_eq!(popup_policy(false, true), PopupPolicy::Hide);
        assert_eq!(popup_policy(false, false), PopupPolicy::Hide);
        assert_eq!(
            popup_policy(true, true),
            PopupPolicy::KeepOpen {
                needs_blur_suppression: true
            }
        );
        assert_eq!(
            popup_policy(true, false),
            PopupPolicy::KeepOpen {
                needs_blur_suppression: false
            }
        );
    }
}
