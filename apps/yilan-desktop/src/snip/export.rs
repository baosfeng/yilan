//! 截图出口：合成标注 → 剪贴板预算选档 → 写剪贴板 → 按 Snipaste_ 命名落盘。
//!
//! 命令层（`snip::commands`）只负责取会话 / 抓屏 / 拼参数，然后调 [`compose_png`] 与
//! [`publish_png`]；本文件不依赖 tauri，便于单测。

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use yilan_core::snip::annotation::Annotation;
use yilan_core::snip::beautify::{self, OutputStyle};
use yilan_core::snip::budget::{self, BudgetTier, PASTEBOARD_BUDGET_BYTES};
use yilan_core::snip::geometry::{Point, Rect};
use yilan_core::snip::{naming, SnipFormat};
use yilan_platform::clipboard::ClipboardPort;
use yilan_platform::snip::compose::{self, Bitmap};
use yilan_platform::snip::SnipRect;

/// 快速保存目录（契约 §1.8，键 `snip.quickSaveDirectoryPath` 的默认值）。
pub const QUICK_SAVE_FOLDER: &str = "NetworkMonitor Snips";
/// 剪贴板 PNG UTI。
pub const PNG_UTI: &str = "public.png";
/// 剪贴板 JPEG UTI。
pub const JPEG_UTI: &str = "public.jpeg";

/// 导出结果（命令层转 DTO / 事件）。
#[derive(Clone, Debug)]
pub struct SnipExport {
    pub path: PathBuf,
    /// 落盘字节数。
    pub bytes: usize,
    pub pixel_w: u32,
    pub pixel_h: u32,
    pub scale: f64,
}

/// 剪贴板载荷：预算选中的档位与最终编码字节。
#[derive(Clone, Debug)]
pub struct ClipboardPayload {
    pub tier: BudgetTier,
    pub bytes: Vec<u8>,
    /// 三档全部超预算（仍返回最小的一档，由调用方决定是否照用）。
    pub over_budget: bool,
}

/// `~/Pictures/NetworkMonitor Snips/`；取不到用户目录返回 None（上层显示「—」）。
pub fn quick_save_dir() -> Option<PathBuf> {
    dirs::home_dir().map(|home| home.join("Pictures").join(QUICK_SAVE_FOLDER))
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or_default()
}

/// 落盘：目录不存在就建，同秒重名加序号，返回最终路径。
pub fn save_png(directory: &Path, timestamp_ms: i64, png: &[u8]) -> Result<PathBuf, String> {
    fs::create_dir_all(directory).map_err(|error| format!("创建截图目录失败：{error}"))?;
    let base = naming::file_name(timestamp_ms, SnipFormat::Png);
    let name = naming::unique_file_name_with(&base, |candidate| directory.join(candidate).exists());
    let path = directory.join(name);
    fs::write(&path, png).map_err(|error| format!("写截图文件失败：{error}"))?;
    Ok(path)
}

/// 命名模板落盘（M11.5）：目录不存在就建，冲突按模板规则（含 `{seq}` 或 `_2` 追加）。
pub fn save_png_with_template(
    directory: &Path,
    timestamp_ms: i64,
    png: &[u8],
    format: SnipFormat,
    template: &str,
) -> Result<PathBuf, String> {
    fs::create_dir_all(directory).map_err(|error| format!("创建截图目录失败：{error}"))?;
    let name = naming::unique_template_name(template, timestamp_ms, format, |candidate| {
        directory.join(candidate).exists()
    });
    let path = directory.join(name);
    fs::write(&path, png).map_err(|error| format!("写截图文件失败：{error}"))?;
    Ok(path)
}

/// 输出增强：按预设合成背景留白 / 圆角 / 阴影；`none` 原样返回（不重编码）。
pub fn apply_preset(png: &[u8], style: OutputStyle, scale: f64) -> Result<Vec<u8>, String> {
    if style.preset == beautify::OutputPreset::None {
        return Ok(png.to_vec());
    }
    let bitmap = Bitmap::from_png(png).map_err(|error| error.message())?;
    let width = bitmap.width();
    let height = bitmap.height();
    let plan = beautify::plan(style.preset, width, height, scale);
    let rgba = beautify::compose_rgba(bitmap.rgba(), width, height, style, scale)?;
    Bitmap::from_rgba(rgba, plan.output_w, plan.output_h)
        .map_err(|error| error.message())?
        .to_png()
        .map_err(|error| error.message())
}

/// 整屏背景 PNG + 选区（本屏本地点）+ 标注 → 合成后的 PNG（确认 / 预览链路用）。
///
/// `scale` = 背景图像素 ÷ 屏幕点；选区先乘 scale 再 `integral`（与抓屏同口径），
/// 越界部分裁掉，标注原点按裁剪偏移回填，保证不整体偏移。
pub fn compose_png(
    backdrop_png: &[u8],
    selection: SnipRect,
    annotations: &[Annotation],
    scale: f64,
) -> Result<Vec<u8>, String> {
    let backdrop = Bitmap::from_png(backdrop_png).map_err(|error| error.message())?;
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let raw = Rect::new(
        selection.x * scale,
        selection.y * scale,
        selection.w * scale,
        selection.h * scale,
    )
    .integral();
    let available = Rect::new(0.0, 0.0, backdrop.width() as f64, backdrop.height() as f64);
    let crop = raw
        .intersection(available)
        .ok_or_else(|| "选区不在捕获图内".to_string())?;
    let cropped = backdrop.crop(crop);
    let origin = Point::new(
        selection.x + (crop.x - raw.x) / scale,
        selection.y + (crop.y - raw.y) / scale,
    );
    compose::compose(&cropped, origin, scale, annotations)
        .to_png()
        .map_err(|error| error.message())
}

/// 已压平的 PNG（覆盖层 canvas 合成好标注）：按预算复制 + Snipaste_ 落盘（旧默认路径，单测保留）。
#[allow(dead_code)]
pub fn publish_png(
    png: &[u8],
    scale: f64,
    directory: &Path,
    timestamp_ms: i64,
    port: &dyn ClipboardPort,
) -> Result<SnipExport, String> {
    let bitmap = Bitmap::from_png(png).map_err(|error| error.message())?;
    let payload = clipboard_payload(&bitmap, scale)?;
    if payload.over_budget {
        eprintln!(
            "yilan: 截图超过剪贴板 1MB 预算，已降到 {}（{} 字节）",
            payload.tier.label(),
            payload.bytes.len()
        );
    }
    if let Err(error) = port.write_image(&payload.bytes, clipboard_uti(payload.tier)) {
        eprintln!("yilan: 截图复制到剪贴板失败 {error}");
    }
    let path = save_png(directory, timestamp_ms, png)?;
    Ok(SnipExport {
        path,
        bytes: png.len(),
        pixel_w: bitmap.width(),
        pixel_h: bitmap.height(),
        scale,
    })
}

/// M11.5 发布：先按输出预设合成成品，再剪贴板预算复制 + 模板命名落盘。
/// 返回的像素尺寸 = 成品尺寸；`bytes` = 成品字节数。
#[allow(clippy::too_many_arguments)]
pub fn publish_png_with(
    png: &[u8],
    scale: f64,
    directory: &Path,
    timestamp_ms: i64,
    port: &dyn ClipboardPort,
    style: OutputStyle,
    template: &str,
) -> Result<SnipExport, String> {
    let output = apply_preset(png, style, scale)?;
    let bitmap = Bitmap::from_png(&output).map_err(|error| error.message())?;
    let payload = clipboard_payload(&bitmap, scale)?;
    if payload.over_budget {
        eprintln!(
            "yilan: 截图超过剪贴板 1MB 预算，已降到 {}（{} 字节）",
            payload.tier.label(),
            payload.bytes.len()
        );
    }
    if let Err(error) = port.write_image(&payload.bytes, clipboard_uti(payload.tier)) {
        eprintln!("yilan: 截图复制到剪贴板失败 {error}");
    }
    let path = save_png_with_template(directory, timestamp_ms, &output, SnipFormat::Png, template)?;
    Ok(SnipExport {
        path,
        bytes: output.len(),
        pixel_w: bitmap.width(),
        pixel_h: bitmap.height(),
        scale,
    })
}

/// 无标注路径（滚动截图 / 全屏热键）也按当前设置应用预设与命名模板，并写一条历史。
/// `original_png` 是未烧标注的成品；`selection` 是屏本地点选区。
#[allow(clippy::too_many_arguments)]
pub fn publish_with_settings(
    original_png: &[u8],
    scale: f64,
    directory: &Path,
    timestamp_ms: i64,
    port: &dyn ClipboardPort,
    selection: Rect,
    display_id: u32,
    mode: &str,
) -> Result<SnipExport, String> {
    let snip = crate::settings::SettingsStore::new().current().snip;
    let style = OutputStyle::from_parts(&snip.output_preset, &snip.output_background);
    let exported = publish_png_with(
        original_png,
        scale,
        directory,
        timestamp_ms,
        port,
        style,
        &snip.naming_template,
    )?;
    record_plain_history(
        original_png,
        &exported,
        selection,
        display_id,
        scale,
        timestamp_ms,
        style.preset.slug(),
        mode,
        snip.history_limit,
    );
    Ok(exported)
}

/// 写一条无标注历史（失败只记日志，不影响保存成功）。
#[allow(clippy::too_many_arguments)]
fn record_plain_history(
    original_png: &[u8],
    exported: &SnipExport,
    selection: Rect,
    display_id: u32,
    scale: f64,
    timestamp_ms: i64,
    preset: &str,
    mode: &str,
    history_limit: i64,
) {
    use yilan_core::snip::history::{
        AnnotationSidecar, RectJson, SnipHistoryEntry, SIDECAR_VERSION,
    };
    let Some(store) = crate::snip::history_store::store() else {
        return;
    };
    let id = store.load().next_id(timestamp_ms, &[]);
    let selection = RectJson {
        x: selection.x,
        y: selection.y,
        w: selection.w,
        h: selection.h,
    };
    let sidecar = AnnotationSidecar {
        version: SIDECAR_VERSION,
        annotations: Vec::new(),
        selection,
        crop: selection,
        scale,
    };
    let entry = SnipHistoryEntry {
        id: id.clone(),
        created_at: timestamp_ms,
        width: selection.w,
        height: selection.h,
        pixel_width: exported.pixel_w,
        pixel_height: exported.pixel_h,
        original_path: crate::snip::history_store::HistoryStore::rel_original(&id),
        output_path: exported.path.to_string_lossy().into_owned(),
        thumbnail_path: crate::snip::history_store::HistoryStore::rel_thumbnail(&id),
        sidecar_path: crate::snip::history_store::HistoryStore::rel_sidecar(&id),
        selection,
        crop: selection,
        scale,
        display_id,
        mode: mode.to_string(),
        format: "png".to_string(),
        preset: preset.to_string(),
        annotation_count: 0,
    };
    let limit = history_limit.clamp(1, 20) as usize;
    if let Err(error) = sidecar
        .to_json_pretty()
        .and_then(|json| store.push_with_assets(entry, original_png, &json, limit))
    {
        eprintln!("yilan: 写截图历史失败（不影响保存）：{error}");
    }
}

/// 按 1MB 预算编码三档（2x PNG → 1x PNG → JPEG 0.85），返回选中档位的字节。
pub fn clipboard_payload(bitmap: &Bitmap, scale: f64) -> Result<ClipboardPayload, String> {
    let png_2x = bitmap.to_png().map_err(|error| error.message())?;
    let one_x = if scale > 1.0 {
        bitmap.resized_by(1.0 / scale)
    } else {
        bitmap.clone()
    };
    let png_1x = one_x.to_png().map_err(|error| error.message())?;
    let jpeg_1x = one_x
        .to_jpeg(compose::JPEG_QUALITY)
        .map_err(|error| error.message())?;
    let sizes = [Some(png_2x.len()), Some(png_1x.len()), Some(jpeg_1x.len())];
    let choice = budget::decide_from_sizes(sizes, PASTEBOARD_BUDGET_BYTES)
        .ok_or_else(|| "三档编码全部失败".to_string())?;
    let bytes = match choice.tier {
        BudgetTier::Png2x => png_2x,
        BudgetTier::Png1x => png_1x,
        BudgetTier::Jpeg085 => jpeg_1x,
    };
    Ok(ClipboardPayload {
        tier: choice.tier,
        bytes,
        over_budget: choice.over_budget,
    })
}

/// 档位 → 剪贴板 UTI。
pub fn clipboard_uti(tier: BudgetTier) -> &'static str {
    match tier {
        BudgetTier::Png2x | BudgetTier::Png1x => PNG_UTI,
        BudgetTier::Jpeg085 => JPEG_UTI,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    use yilan_core::snip::annotation::{AnnotationKind, Rgba};
    use yilan_platform::clipboard::{ClipboardRead, SourceApp};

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
        let pid = std::process::id();
        let directory = std::env::temp_dir().join(format!("yilan-snip-test-{tag}-{pid}"));
        let _ = fs::remove_dir_all(&directory);
        directory
    }

    #[test]
    fn quick_save_dir_points_at_pictures() {
        let directory = quick_save_dir().expect("有用户目录");
        assert!(directory.ends_with(QUICK_SAVE_FOLDER));
        assert!(directory.to_string_lossy().contains("Pictures"));
    }

    #[test]
    fn save_png_names_with_snipaste_prefix_and_dedupes() {
        let directory = temp_dir("save");
        let first = save_png(&directory, 1_704_135_845_000, b"png-1").expect("写第一张");
        assert_eq!(
            first.file_name().and_then(|name| name.to_str()),
            Some("Snipaste_2024-01-02_03-04-05.png")
        );
        assert_eq!(fs::read(&first).unwrap(), b"png-1");
        let second = save_png(&directory, 1_704_135_845_000, b"png-2").expect("写第二张");
        assert_eq!(
            second.file_name().and_then(|name| name.to_str()),
            Some("Snipaste_2024-01-02_03-04-05_2.png")
        );
        let _ = fs::remove_dir_all(&directory);
    }

    #[test]
    fn clipboard_payload_prefers_2x_png_for_small_image() {
        let bitmap = Bitmap::new(32, 24, Rgba::new(10, 20, 30, 255));
        let payload = clipboard_payload(&bitmap, 2.0).expect("编码成功");
        assert_eq!(payload.tier, BudgetTier::Png2x);
        assert!(!payload.over_budget);
        assert!(payload.bytes.starts_with(&[0x89, b'P', b'N', b'G']));
        assert_eq!(clipboard_uti(payload.tier), PNG_UTI);
        assert_eq!(clipboard_uti(BudgetTier::Jpeg085), JPEG_UTI);
    }

    #[test]
    fn compose_png_crops_selection_and_burns_annotations() {
        let backdrop = Bitmap::new(100, 100, Rgba::new(255, 255, 255, 255))
            .to_png()
            .expect("编码背景");
        let mut outline = Annotation::new(
            1,
            AnnotationKind::Rectangle,
            Point::new(15.0, 15.0),
            Point::new(35.0, 30.0),
        );
        outline.style.color = Rgba::new(255, 0, 0, 255);
        outline.style.line_width = 2.0;
        let png = compose_png(
            &backdrop,
            SnipRect::new(10.0, 10.0, 30.0, 20.0),
            &[outline],
            2.0,
        )
        .expect("合成成功");
        let composed = Bitmap::from_png(&png).expect("解码合成图");
        assert_eq!((composed.width(), composed.height()), (60, 40));
        // 标注 (15,15) − 选区原点 (10,10) = (5,5) × scale 2 → 像素 (10,10)
        assert_eq!(composed.pixel(10, 20).expect("图内").g, 0);
        assert_eq!(
            composed.pixel(2, 2).expect("图内"),
            Rgba::new(255, 255, 255, 255)
        );
    }

    #[test]
    fn publish_png_copies_budgeted_image_and_saves_png() {
        let directory = temp_dir("publish");
        let png = Bitmap::new(24, 16, Rgba::new(0, 128, 0, 255))
            .to_png()
            .expect("编码");
        let port = RecordingPort::default();
        let outcome =
            publish_png(&png, 2.0, &directory, 1_704_135_845_000, &port).expect("发布成功");
        assert_eq!((outcome.pixel_w, outcome.pixel_h), (24, 16));
        assert_eq!(
            outcome.path.file_name().and_then(|name| name.to_str()),
            Some("Snipaste_2024-01-02_03-04-05.png")
        );
        assert_eq!(outcome.bytes, png.len());
        assert_eq!(port.written.lock().expect("测试锁").len(), 1);
        let _ = fs::remove_dir_all(&directory);
    }

    #[test]
    fn apply_preset_none_is_byte_identical_and_card_grows_canvas() {
        let source = Bitmap::new(10, 8, Rgba::new(255, 0, 0, 255))
            .to_png()
            .expect("编码");
        let none = apply_preset(&source, OutputStyle::default(), 2.0).expect("none");
        assert_eq!(none, source, "默认预设不得改变原字节");

        let card = OutputStyle {
            preset: beautify::OutputPreset::Card,
            background: Rgba::new(255, 255, 255, 255),
        };
        let out = apply_preset(&source, card, 1.0).expect("card");
        let decoded = Bitmap::from_png(&out).expect("解码");
        // card: padding 32 两侧 → 10+64 × 8+64
        assert_eq!((decoded.width(), decoded.height()), (74, 72));
        assert_eq!(
            decoded.pixel(0, 0).expect("图内"),
            Rgba::new(255, 255, 255, 255)
        );
        assert_eq!(
            decoded.pixel(37, 36).expect("图内"),
            Rgba::new(255, 0, 0, 255)
        );
    }

    #[test]
    fn template_save_uses_placeholder_and_collision() {
        let directory = temp_dir("template");
        let first = save_png_with_template(
            &directory,
            1_704_135_845_000,
            b"a",
            SnipFormat::Png,
            "shot_{date}{seq}",
        )
        .expect("第一张");
        assert_eq!(
            first.file_name().and_then(|name| name.to_str()),
            Some("shot_2024-01-02.png")
        );
        let second = save_png_with_template(
            &directory,
            1_704_135_845_000,
            b"b",
            SnipFormat::Png,
            "shot_{date}{seq}",
        )
        .expect("第二张");
        assert_eq!(
            second.file_name().and_then(|name| name.to_str()),
            Some("shot_2024-01-02_2.png")
        );
        let third = save_png_with_template(
            &directory,
            1_704_135_845_000,
            b"c",
            SnipFormat::Png,
            "shot_{date}{seq}",
        )
        .expect("第三张");
        assert_eq!(
            third.file_name().and_then(|name| name.to_str()),
            Some("shot_2024-01-02_3.png")
        );
        let _ = fs::remove_dir_all(&directory);
    }
}
