//! 提交收尾编排（M16.1）：合成后的「落盘 / 仅复制」与历史写入。
//!
//! 不依赖 Tauri state，可在隔离临时目录 + 注入 ClipboardPort / HistoryStore 下单测。
//! 口径：`yilan_core::snip::after_capture::commit_plan` —— 默认确认动作由
//! `snip.afterCapture.action` 决定（saveAndCopy / saveOnly / copyOnly）；
//! 仅复制（显式 ⌘⇧C 或 copyOnly 动作）时由 `snip.autoSaveAfterCopy` 决定是否同时落盘并写历史。

use yilan_core::settings2::SnipSettings;
use yilan_core::snip::after_capture::{commit_plan, AfterCaptureAction, CommitPlan};
use yilan_core::snip::OutputStyle;
use yilan_platform::clipboard::ClipboardPort;
use yilan_platform::snip::SnipRect;

use super::commands::AnnotationDto;
use super::export;
use super::history_store::HistoryStore;

/// 一次提交收尾的结果：`exported = Some` 表示已落盘并（按计划）写历史；
/// `None` = 仅复制未落盘（`copied_bytes` 为剪贴板载荷字节数）。
#[derive(Clone, Debug)]
pub struct CommitFinal {
    pub exported: Option<export::SnipExport>,
    pub copied_bytes: usize,
    pub pixel_w: u32,
    pub pixel_h: u32,
    pub scale: f64,
}

/// 供命令层在关窗/合成前判断落盘口径（与 `finalize_commit` 同一来源）。
pub fn plan_commit(copy_only: bool, snip: &SnipSettings) -> CommitPlan {
    let action = AfterCaptureAction::from_slug(&snip.after_capture.action).unwrap_or_default();
    commit_plan(action, snip.auto_save_after_copy, copy_only)
}

/// M24 D8：⌘⇧S 另存为设置覆盖 —— 保存目录改用所选目录（不受快速保存路径设置限制），
/// 且总是落盘 + 复制 + 写历史（忽略「仅复制」类动作设置）。空目录串视为未指定。
pub fn apply_save_as_dir(snip: &mut SnipSettings, save_as_dir: Option<&str>) {
    if let Some(dir) = save_as_dir.map(str::trim).filter(|dir| !dir.is_empty()) {
        snip.quick_save_directory_path = dir.to_string();
        snip.after_capture.action = AfterCaptureAction::SaveAndCopy.slug().to_string();
    }
}

/// 合成后的统一收尾：按计划只写剪贴板，或落盘（saveOnly 不复制）+ 写历史。
#[allow(clippy::too_many_arguments)]
pub fn finalize_commit(
    png: &[u8],
    original_png: Option<&[u8]>,
    scale: f64,
    snip: &SnipSettings,
    preset: Option<&str>,
    timestamp: i64,
    port: &dyn ClipboardPort,
    history: Option<&HistoryStore>,
    annotations: &[AnnotationDto],
    rect: SnipRect,
    display_id: u32,
    copy_only: bool,
) -> Result<CommitFinal, String> {
    let plan = plan_commit(copy_only, snip);
    if !plan.save_file {
        // 仅复制且 autoSaveAfterCopy=false：不读/不创建保存目录、不落盘、不写历史。
        let copied = export::copy_selection_output(png, scale, snip, preset, port)?;
        return Ok(CommitFinal {
            exported: None,
            copied_bytes: copied.bytes,
            pixel_w: copied.pixel_w,
            pixel_h: copied.pixel_h,
            scale: copied.scale,
        });
    }
    let style =
        OutputStyle::from_parts(&snip.output_preset, &snip.output_background).with_override(preset);
    // saveOnly：只落盘不写剪贴板；saveAndCopy / 仅复制+autoSave：照旧同时复制。
    let clipboard = plan.copy.then_some(port);
    let exported = export::save_selection_output(png, scale, snip, preset, timestamp, clipboard)?;
    if plan.record_history {
        record_history(
            history,
            original_png,
            annotations,
            rect,
            display_id,
            scale,
            timestamp,
            &exported,
            style.preset.slug(),
            "region",
            snip.history_limit,
        );
    }
    Ok(CommitFinal {
        pixel_w: exported.pixel_w,
        pixel_h: exported.pixel_h,
        scale: exported.scale,
        exported: Some(exported),
        copied_bytes: 0,
    })
}

/// 标注 DTO → sidecar JSON（保留覆盖层形状：id 由序号补，空 anchor 去掉）。
fn annotation_sidecar_json(dto: &AnnotationDto, index: usize) -> serde_json::Value {
    let mut value = serde_json::to_value(dto).unwrap_or_else(|_| serde_json::json!({}));
    if let Some(object) = value.as_object_mut() {
        object.insert("id".to_string(), serde_json::json!(index + 1));
        if dto.anchor.trim().is_empty() {
            object.remove("anchor");
        }
        if dto.image.trim().is_empty() {
            object.remove("image");
        }
    }
    value
}

/// 记录一条历史（失败只打日志，不影响保存成功）。
#[allow(clippy::too_many_arguments)]
fn record_history(
    store: Option<&HistoryStore>,
    original_png: Option<&[u8]>,
    annotations: &[AnnotationDto],
    rect: SnipRect,
    display_id: u32,
    scale: f64,
    timestamp: i64,
    exported: &export::SnipExport,
    preset: &str,
    mode: &str,
    history_limit: i64,
) {
    let Some(original) = original_png else {
        return;
    };
    let Some(store) = store else {
        return;
    };
    use yilan_core::snip::history::{AnnotationSidecar, RectJson, SIDECAR_VERSION};
    let file = store.load();
    let id = file.next_id(timestamp, &[]);
    let selection = RectJson {
        x: rect.x,
        y: rect.y,
        w: rect.w,
        h: rect.h,
    };
    let sidecar = AnnotationSidecar {
        version: SIDECAR_VERSION,
        annotations: annotations
            .iter()
            .enumerate()
            .map(|(index, dto)| annotation_sidecar_json(dto, index))
            .collect(),
        selection,
        crop: selection,
        scale,
    };
    let entry = yilan_core::snip::history::SnipHistoryEntry {
        id: id.clone(),
        created_at: timestamp,
        width: rect.w,
        height: rect.h,
        pixel_width: exported.pixel_w,
        pixel_height: exported.pixel_h,
        original_path: HistoryStore::rel_original(&id),
        output_path: exported.path.to_string_lossy().into_owned(),
        thumbnail_path: HistoryStore::rel_thumbnail(&id),
        sidecar_path: HistoryStore::rel_sidecar(&id),
        selection,
        crop: selection,
        scale,
        display_id,
        mode: mode.to_string(),
        format: export::format_label(yilan_core::snip::SnipFormat::from_path(
            &exported.path.to_string_lossy(),
        ))
        .to_string(),
        preset: preset.to_string(),
        annotation_count: annotations.len(),
    };
    let limit = history_limit.clamp(1, 20) as usize;
    if let Err(error) = sidecar
        .to_json_pretty()
        .and_then(|json| store.push_with_assets(entry, original, &json, limit))
    {
        eprintln!("yilan: 写截图历史失败（不影响保存）：{error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::Mutex;

    use yilan_core::snip::annotation::Rgba;
    use yilan_platform::clipboard::{ClipboardRead, SourceApp};
    use yilan_platform::snip::compose::Bitmap;

    #[derive(Default)]
    struct RecordingPort {
        written: Mutex<Vec<(String, Vec<u8>)>>,
    }

    impl ClipboardPort for RecordingPort {
        fn change_count(&self) -> Option<i64> {
            None
        }

        fn read(&self, _ignored_bundle_ids: &[String]) -> Result<ClipboardRead, String> {
            Err("测试端口不读取".to_string())
        }

        fn write_text(&self, _text: &str) -> Result<(), String> {
            Ok(())
        }

        fn write_image(&self, bytes: &[u8], uti: &str) -> Result<(), String> {
            self.written
                .lock()
                .expect("测试锁")
                .push((uti.to_string(), bytes.to_vec()));
            Ok(())
        }

        fn write_files(&self, _paths: &[PathBuf]) -> Result<(), String> {
            Ok(())
        }

        fn accessibility_trusted(&self) -> bool {
            false
        }

        fn synthesize_paste(&self) -> bool {
            false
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

    fn temp_dir(tag: &str) -> PathBuf {
        let directory =
            std::env::temp_dir().join(format!("yilan-commit-flow-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&directory);
        directory
    }

    fn png() -> Vec<u8> {
        Bitmap::new(24, 16, Rgba::new(255, 0, 0, 255))
            .to_png()
            .expect("编码")
    }

    fn settings(directory: &std::path::Path, auto_save: bool) -> SnipSettings {
        settings_with(directory, auto_save, "saveAndCopy")
    }

    fn settings_with(directory: &std::path::Path, auto_save: bool, action: &str) -> SnipSettings {
        SnipSettings {
            auto_save_after_copy: auto_save,
            after_capture: yilan_core::settings2::AfterCaptureSettings {
                action: action.to_string(),
                ..Default::default()
            },
            quick_save_directory_path: directory.to_string_lossy().into_owned(),
            output_preset: "none".into(),
            save_format: "png".into(),
            naming_template: "shot_{seq}".into(),
            ..SnipSettings::default()
        }
    }

    fn rect() -> SnipRect {
        SnipRect::new(0.0, 0.0, 10.0, 8.0)
    }

    #[test]
    fn copy_only_without_autosave_writes_only_clipboard() {
        let dir = temp_dir("copy-only");
        let history_dir = temp_dir("copy-only-history");
        let snip = settings(&dir, false);
        let png = png();
        let port = RecordingPort::default();
        let history = HistoryStore::new(history_dir.clone());
        let out = finalize_commit(
            &png,
            Some(&png),
            1.0,
            &snip,
            None,
            1_704_135_845_000,
            &port,
            Some(&history),
            &[],
            rect(),
            1,
            true,
        )
        .expect("仅复制");
        assert!(out.exported.is_none(), "不落盘");
        assert!(!dir.exists(), "不创建保存目录、不写文件");
        assert!(history.load().entries.is_empty(), "不写历史条目");
        assert!(!history.root().exists(), "不创建历史目录");
        let written = port.written.lock().expect("测试锁");
        assert_eq!(written.len(), 1, "写一次剪贴板");
        assert_eq!(written[0].0, export::PNG_UTI);
        assert_eq!(out.copied_bytes, written[0].1.len());
        assert!(out.copied_bytes > 0);
        assert_eq!((out.pixel_w, out.pixel_h), (24, 16));
        drop(written);
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&history_dir);
    }

    #[test]
    fn copy_only_with_autosave_saves_file_and_writes_history() {
        let dir = temp_dir("copy-only-autosave");
        let history_dir = temp_dir("copy-only-autosave-history");
        let snip = settings(&dir, true);
        let png = png();
        let port = RecordingPort::default();
        let history = HistoryStore::new(history_dir.clone());
        let out = finalize_commit(
            &png,
            Some(&png),
            1.0,
            &snip,
            None,
            1_704_135_845_000,
            &port,
            Some(&history),
            &[],
            rect(),
            1,
            true,
        )
        .expect("仅复制 + 自动保存");
        let exported = out.exported.expect("应落盘");
        assert_eq!(fs::read(&exported.path).expect("读落盘文件"), png);
        assert_eq!(history.load().entries.len(), 1, "写一条历史");
        assert_eq!(port.written.lock().expect("测试锁").len(), 1);
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&history_dir);
    }

    #[test]
    fn default_confirm_keeps_saving_copying_and_history() {
        let dir = temp_dir("default");
        let reference_dir = temp_dir("default-ref");
        let history_dir = temp_dir("default-history");
        let timestamp = 1_704_135_845_000;
        let snip = settings(&dir, false);
        let mut reference_snip = snip.clone();
        reference_snip.quick_save_directory_path = reference_dir.to_string_lossy().into_owned();
        let png = png();
        // 旧默认路径的基准产物：同一输入 / 设置 / 时间戳。
        let reference_port = RecordingPort::default();
        let reference = export::save_selection_output(
            &png,
            1.0,
            &reference_snip,
            None,
            timestamp,
            Some(&reference_port),
        )
        .expect("旧默认路径");
        let port = RecordingPort::default();
        let history = HistoryStore::new(history_dir.clone());
        let out = finalize_commit(
            &png,
            Some(&png),
            1.0,
            &snip,
            None,
            timestamp,
            &port,
            Some(&history),
            &[],
            rect(),
            1,
            false,
        )
        .expect("默认确认");
        let exported = out.exported.expect("默认确认必落盘");
        assert_eq!(
            fs::read(&exported.path).expect("读落盘"),
            fs::read(&reference.path).expect("读基准"),
            "默认确认落盘字节与旧路径一致"
        );
        assert_eq!(exported.bytes, reference.bytes);
        assert_eq!(history.load().entries.len(), 1, "默认确认写历史");
        let written = port.written.lock().expect("测试锁");
        assert_eq!(written.len(), 1);
        assert_eq!(
            written[0].1,
            reference_port.written.lock().expect("测试锁")[0].1,
            "默认确认剪贴板载荷与旧路径一致"
        );
        drop(written);
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&reference_dir);
        let _ = fs::remove_dir_all(&history_dir);
    }

    #[test]
    fn save_only_action_writes_file_and_history_without_clipboard() {
        let dir = temp_dir("save-only");
        let history_dir = temp_dir("save-only-history");
        let snip = settings_with(&dir, false, "saveOnly");
        let png = png();
        let port = RecordingPort::default();
        let history = HistoryStore::new(history_dir.clone());
        let out = finalize_commit(
            &png,
            Some(&png),
            1.0,
            &snip,
            None,
            1_704_135_845_000,
            &port,
            Some(&history),
            &[],
            rect(),
            1,
            false,
        )
        .expect("saveOnly");
        let exported = out.exported.expect("saveOnly 必落盘");
        assert_eq!(fs::read(&exported.path).expect("读落盘文件"), png);
        assert_eq!(history.load().entries.len(), 1, "saveOnly 写历史");
        assert!(
            port.written.lock().expect("测试锁").is_empty(),
            "saveOnly 不写剪贴板"
        );
        assert_eq!(out.copied_bytes, 0);
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&history_dir);
    }

    #[test]
    fn copy_only_action_without_autosave_does_not_save_or_record_history() {
        let dir = temp_dir("copy-only-action");
        let history_dir = temp_dir("copy-only-action-history");
        let snip = settings_with(&dir, false, "copyOnly");
        let png = png();
        let port = RecordingPort::default();
        let history = HistoryStore::new(history_dir.clone());
        let out = finalize_commit(
            &png,
            Some(&png),
            1.0,
            &snip,
            None,
            1_704_135_845_000,
            &port,
            Some(&history),
            &[],
            rect(),
            1,
            false,
        )
        .expect("copyOnly 动作");
        assert!(out.exported.is_none(), "copyOnly 不落盘");
        assert!(!dir.exists(), "不创建保存目录");
        assert!(history.load().entries.is_empty(), "不写历史");
        assert_eq!(port.written.lock().expect("测试锁").len(), 1);
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&history_dir);
    }

    #[test]
    fn copy_only_action_with_autosave_saves_copies_and_records_history() {
        let dir = temp_dir("copy-only-action-autosave");
        let history_dir = temp_dir("copy-only-action-autosave-history");
        let snip = settings_with(&dir, true, "copyOnly");
        let png = png();
        let port = RecordingPort::default();
        let history = HistoryStore::new(history_dir.clone());
        let out = finalize_commit(
            &png,
            Some(&png),
            1.0,
            &snip,
            None,
            1_704_135_845_000,
            &port,
            Some(&history),
            &[],
            rect(),
            1,
            false,
        )
        .expect("copyOnly + autoSave");
        assert!(out.exported.is_some(), "开启 autoSave 时落盘");
        assert_eq!(history.load().entries.len(), 1);
        assert_eq!(port.written.lock().expect("测试锁").len(), 1);
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&history_dir);
    }

    #[test]
    fn explicit_copy_only_overrides_save_only_action() {
        let dir = temp_dir("explicit-copy");
        let snip = settings_with(&dir, false, "saveOnly");
        let plan = plan_commit(true, &snip);
        assert!(!plan.save_file && plan.copy && !plan.record_history);
        let snip = settings_with(&dir, false, "bogus");
        let plan = plan_commit(false, &snip);
        assert!(plan.save_file && plan.copy && plan.record_history && plan.notify);
    }

    #[test]
    fn save_as_dir_overrides_quick_save_dir_and_forces_save() {
        let dir = temp_dir("save-as");
        let picked = temp_dir("save-as-picked");
        let history_dir = temp_dir("save-as-history");
        // 用户设置是「仅复制且不自动保存」——另存为仍必须落盘。
        let mut snip = settings_with(&dir, false, "copyOnly");
        assert!(!plan_commit(false, &snip).save_file);
        apply_save_as_dir(&mut snip, Some(picked.to_string_lossy().as_ref()));
        let plan = plan_commit(false, &snip);
        assert!(
            plan.save_file && plan.copy && plan.record_history,
            "另存为总是保存 + 复制 + 写历史"
        );
        assert_eq!(snip.quick_save_directory_path, picked.to_string_lossy());
        let png = png();
        let port = RecordingPort::default();
        let history = HistoryStore::new(history_dir.clone());
        let out = finalize_commit(
            &png,
            Some(&png),
            1.0,
            &snip,
            None,
            1_704_135_845_000,
            &port,
            Some(&history),
            &[],
            rect(),
            1,
            false,
        )
        .expect("另存为");
        let exported = out.exported.expect("另存为必落盘");
        assert!(exported.path.starts_with(&picked), "保存到所选目录");
        assert!(!dir.exists(), "不写入设置里的快速保存目录");
        assert_eq!(history.load().entries.len(), 1, "另存为写历史");
        assert_eq!(
            port.written.lock().expect("测试锁").len(),
            1,
            "另存为复制到剪贴板"
        );
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&picked);
        let _ = fs::remove_dir_all(&history_dir);
    }

    #[test]
    fn save_as_dir_none_or_blank_keeps_settings() {
        let dir = temp_dir("save-as-none");
        let mut snip = settings_with(&dir, false, "saveOnly");
        let before = snip.clone();
        apply_save_as_dir(&mut snip, None);
        apply_save_as_dir(&mut snip, Some("  "));
        assert_eq!(
            snip.quick_save_directory_path,
            before.quick_save_directory_path
        );
        assert_eq!(snip.after_capture.action, before.after_capture.action);
    }

    #[test]
    fn annotation_sidecar_json_keeps_sticker_image_and_omits_empty_image() {
        let sticker: AnnotationDto = serde_json::from_str(
            r##"{"kind":"sticker","image":"data:image/png;base64,AAAA","start":{"x":0,"y":0},"end":{"x":10,"y":10}}"##,
        )
        .unwrap();
        let json = annotation_sidecar_json(&sticker, 0);
        assert_eq!(json["image"], "data:image/png;base64,AAAA");
        assert_eq!(json["id"], 1);
        let bubble: AnnotationDto =
            serde_json::from_str(r##"{"kind":"bubble","text":"hi"}"##).unwrap();
        let json = annotation_sidecar_json(&bubble, 1);
        assert!(
            json.get("image").is_none(),
            "非贴纸不写空 image 字段（旧 sidecar 形状不变）"
        );
        assert_eq!(json["id"], 2);
    }
}
