//! 多选区（多窗口 / 多控件）抓取 + 竖向拼合（M16.4 P1-2）。
//!
//! 独立 helper（不并入 output-tools 的 combine/transform）：只负责「按选区顺序抓屏 →
//! 竖向拼合 → 交给既有 commit_flow 保存/剪贴板/历史」。间隔 8px 不透明纯白，
//! 画布宽度取最宽图、每张水平居中；不缩放。

use std::path::PathBuf;

use yilan_core::settings2::SnipSettings;
use yilan_core::snip::annotation::Rgba;
use yilan_core::snip::geometry::Rect;
use yilan_core::snip::window_hit::clamp_regions;
use yilan_platform::clipboard::ClipboardPort;
use yilan_platform::snip::compose::Bitmap;
use yilan_platform::snip::{CapturedImage, DisplayInfo, SnipRect};

use super::commit_flow;
use super::history_store::HistoryStore;

/// 拼合间隔（像素）。
pub const MULTI_GAP_PX: u32 = 8;
/// 单次多选最多区域数。
pub const MAX_MULTI_REGIONS: usize = 20;
/// 间隔填充色（不透明纯白；输出预设/JPEG 后仍保持可见分隔）。
pub const MULTI_BACKGROUND: Rgba = Rgba::new(255, 255, 255, 255);

/// 一次多选抓取的结果（命令层转 DTO）。
#[derive(Clone, Debug)]
pub struct MultiOutcome {
    pub path: PathBuf,
    pub pixel_w: u32,
    pub pixel_h: u32,
    pub scale: f64,
    pub bytes: usize,
    pub regions: usize,
    pub gap_px: u32,
    pub saved: bool,
}

/// 依次竖向拼合：宽 = 最宽图；每张水平居中；高 = 各图高之和 + gap × (n - 1)。
pub fn stitch_vertical(images: &[Bitmap], gap: u32) -> Result<Bitmap, String> {
    if images.is_empty() {
        return Err("没有可拼合的截图区域".to_string());
    }
    let width = images.iter().map(Bitmap::width).max().unwrap_or(0);
    if width == 0 {
        return Err("区域截图宽度为 0".to_string());
    }
    let mut height: usize = gap as usize * (images.len() - 1);
    for image in images {
        if image.width() == 0 || image.height() == 0 {
            return Err("区域截图尺寸为 0".to_string());
        }
        height = height
            .checked_add(image.height() as usize)
            .ok_or_else(|| "拼合高度溢出".to_string())?;
    }
    let width = width as usize;
    let height = u32::try_from(height).map_err(|_| "拼合高度超出像素上限".to_string())? as usize;
    let total = width
        .checked_mul(height)
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or_else(|| "拼合尺寸溢出".to_string())?;
    let mut rgba = Vec::new();
    rgba.try_reserve_exact(total)
        .map_err(|_| "拼合图像过大，内存不足".to_string())?;
    rgba.resize(total, 0);
    let background = [
        MULTI_BACKGROUND.r,
        MULTI_BACKGROUND.g,
        MULTI_BACKGROUND.b,
        MULTI_BACKGROUND.a,
    ];
    for pixel in rgba.as_chunks_mut::<4>().0 {
        pixel.copy_from_slice(&background);
    }
    let mut top: usize = 0;
    for image in images {
        let image_w = image.width() as usize;
        let image_h = image.height() as usize;
        let left = (width - image_w) / 2;
        let source = image.rgba();
        for row in 0..image_h {
            let dst = ((top + row) * width + left) * 4;
            let src = row * image_w * 4;
            rgba[dst..dst + image_w * 4].copy_from_slice(&source[src..src + image_w * 4]);
        }
        top += image_h + gap as usize;
    }
    Bitmap::from_rgba(rgba, width as u32, height as u32).map_err(|error| error.message())
}

/// 按顺序抓取各选区（全局点矩形）→ 竖向拼合 → 走既有 `finalize_commit`。
///
/// 任一区域抓屏/解码失败立即返回 `Err`（此函数不写盘、不写历史）；成功后由
/// `finalize_commit` 按当前设置决定落盘 / 剪贴板 / 历史。
#[allow(clippy::too_many_arguments)]
pub fn capture_and_commit<F>(
    display: &DisplayInfo,
    regions: &[SnipRect],
    mut capture: F,
    snip: &SnipSettings,
    preset: Option<&str>,
    timestamp: i64,
    port: &dyn ClipboardPort,
    history: Option<&HistoryStore>,
) -> Result<MultiOutcome, String>
where
    F: FnMut(SnipRect) -> Result<CapturedImage, String>,
{
    let bounds = Rect::new(0.0, 0.0, display.frame.w, display.frame.h);
    let local: Vec<Rect> = regions
        .iter()
        .map(|rect| Rect::new(rect.x, rect.y, rect.w, rect.h))
        .collect();
    let normalized = clamp_regions(&local, bounds);
    if normalized.len() < 2 {
        return Err("至少选择 2 个区域".to_string());
    }
    if normalized.len() > MAX_MULTI_REGIONS {
        return Err(format!("最多选择 {MAX_MULTI_REGIONS} 个区域"));
    }
    let mut images: Vec<Bitmap> = Vec::with_capacity(normalized.len());
    for region in &normalized {
        let global = SnipRect::new(
            display.frame.x + region.x,
            display.frame.y + region.y,
            region.w,
            region.h,
        );
        let captured = capture(global)?;
        images.push(
            Bitmap::from_png(&captured.png)
                .map_err(|error| format!("解码区域截图失败：{}", error.message()))?,
        );
    }
    let stitched = stitch_vertical(&images, MULTI_GAP_PX)?;
    let png = stitched.to_png().map_err(|error| error.message())?;
    let scale = display.scale();
    let combined = SnipRect::new(
        0.0,
        0.0,
        stitched.width() as f64 / scale.max(f64::EPSILON),
        stitched.height() as f64 / scale.max(f64::EPSILON),
    );
    let commit = commit_flow::finalize_commit(
        &png,
        Some(&png),
        scale,
        snip,
        preset,
        timestamp,
        port,
        history,
        &[],
        combined,
        display.id,
        false,
    )?;
    let saved = commit.exported.is_some();
    let path = commit
        .exported
        .as_ref()
        .map(|exported| exported.path.clone())
        .unwrap_or_default();
    let bytes = commit
        .exported
        .as_ref()
        .map(|exported| exported.bytes)
        .unwrap_or(commit.copied_bytes);
    Ok(MultiOutcome {
        path,
        pixel_w: commit.pixel_w,
        pixel_h: commit.pixel_h,
        scale: commit.scale,
        bytes,
        regions: normalized.len(),
        gap_px: MULTI_GAP_PX,
        saved,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::Path;
    use std::sync::Mutex;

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

        fn write_files(&self, _paths: &[std::path::PathBuf]) -> Result<(), String> {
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
            std::env::temp_dir().join(format!("yilan-multi-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&directory);
        directory
    }

    fn captured(width: u32, height: u32, fill: Rgba) -> CapturedImage {
        let bitmap = Bitmap::new(width, height, fill);
        CapturedImage {
            png: bitmap.to_png().expect("编码测试图"),
            rgba: bitmap.rgba().to_vec(),
            pixel_w: width,
            pixel_h: height,
        }
    }

    fn settings(directory: &Path) -> SnipSettings {
        SnipSettings {
            quick_save_directory_path: directory.to_string_lossy().into_owned(),
            output_preset: "none".into(),
            save_format: "png".into(),
            naming_template: "shot_{seq}".into(),
            ..SnipSettings::default()
        }
    }

    #[test]
    fn stitch_vertical_centers_and_fills_gaps_with_white() {
        let images = vec![
            Bitmap::new(10, 4, Rgba::new(255, 0, 0, 255)),
            Bitmap::new(16, 6, Rgba::new(0, 0, 255, 255)),
        ];
        let stitched = stitch_vertical(&images, MULTI_GAP_PX).expect("拼合");
        assert_eq!((stitched.width(), stitched.height()), (16, 4 + 8 + 6));
        // 第一张 10 宽居中：左 3px 背景、3..13 红、13..16 背景。
        assert_eq!(stitched.pixel(0, 0), Some(MULTI_BACKGROUND));
        assert_eq!(stitched.pixel(3, 0), Some(Rgba::new(255, 0, 0, 255)));
        assert_eq!(stitched.pixel(12, 3), Some(Rgba::new(255, 0, 0, 255)));
        assert_eq!(stitched.pixel(13, 3), Some(MULTI_BACKGROUND));
        // 间隔 8px 纯白。
        assert_eq!(stitched.pixel(7, 4), Some(MULTI_BACKGROUND));
        assert_eq!(stitched.pixel(7, 11), Some(MULTI_BACKGROUND));
        // 第二张从 y=12 开始、16 宽满行。
        assert_eq!(stitched.pixel(0, 12), Some(Rgba::new(0, 0, 255, 255)));
        assert_eq!(stitched.pixel(15, 17), Some(Rgba::new(0, 0, 255, 255)));
        assert!(stitch_vertical(&[], MULTI_GAP_PX).is_err());
    }

    #[test]
    fn capture_and_commit_stitches_saves_copies_and_records_history() {
        let save_dir = temp_dir("save");
        let history_dir = temp_dir("history");
        let display = DisplayInfo {
            id: 7,
            frame: SnipRect::new(100.0, 50.0, 400.0, 300.0),
            pixel_w: 800,
            pixel_h: 600,
        };
        let regions = [
            SnipRect::new(10.0, 10.0, 20.0, 10.0),
            SnipRect::new(50.0, 40.0, 30.0, 20.0),
        ];
        let mut calls: Vec<SnipRect> = Vec::new();
        let mut index = 0;
        let port = RecordingPort::default();
        let history = HistoryStore::new(history_dir.clone());
        let snip = settings(&save_dir);
        let outcome = capture_and_commit(
            &display,
            &regions,
            |global| {
                calls.push(global);
                index += 1;
                Ok(match index {
                    1 => captured(40, 20, Rgba::new(255, 0, 0, 255)),
                    _ => captured(60, 40, Rgba::new(0, 0, 255, 255)),
                })
            },
            &snip,
            None,
            1_704_135_845_000,
            &port,
            Some(&history),
        )
        .expect("多选提交");
        assert_eq!(
            calls,
            vec![
                SnipRect::new(110.0, 60.0, 20.0, 10.0),
                SnipRect::new(150.0, 90.0, 30.0, 20.0),
            ],
            "全局坐标 = 屏原点 + 本地点，保持数组顺序"
        );
        assert!(outcome.saved);
        assert_eq!(outcome.regions, 2);
        assert_eq!(outcome.gap_px, MULTI_GAP_PX);
        assert_eq!((outcome.pixel_w, outcome.pixel_h), (60, 20 + 8 + 40));
        let file = fs::read(&outcome.path).expect("读落盘");
        assert_eq!(file.len(), outcome.bytes);
        let stitched = Bitmap::from_png(&file).expect("解码落盘");
        assert_eq!((stitched.width(), stitched.height()), (60, 68));
        assert_eq!(stitched.pixel(0, 0), Some(MULTI_BACKGROUND));
        assert_eq!(stitched.pixel(10, 0), Some(Rgba::new(255, 0, 0, 255)));
        // 第一张高 20 → 间隔 y=20..27 → 第二张从 y=28 开始（60 宽满行）。
        assert_eq!(stitched.pixel(0, 20), Some(MULTI_BACKGROUND));
        assert_eq!(stitched.pixel(0, 27), Some(MULTI_BACKGROUND));
        assert_eq!(stitched.pixel(0, 28), Some(Rgba::new(0, 0, 255, 255)));
        assert_eq!(stitched.pixel(59, 67), Some(Rgba::new(0, 0, 255, 255)));
        assert_eq!(
            port.written.lock().expect("测试锁").len(),
            1,
            "默认 saveAndCopy 写一次剪贴板"
        );
        let entries = history.load().entries;
        assert_eq!(entries.len(), 1, "写一条历史");
        assert_eq!((entries[0].pixel_width, entries[0].pixel_height), (60, 68));
        assert_eq!(entries[0].mode, "region");
        assert_eq!(entries[0].annotation_count, 0);
        let _ = fs::remove_dir_all(&save_dir);
        let _ = fs::remove_dir_all(&history_dir);
    }

    #[test]
    fn capture_failure_is_all_or_nothing() {
        let save_dir = temp_dir("fail-save");
        let display = DisplayInfo {
            id: 1,
            frame: SnipRect::new(0.0, 0.0, 400.0, 300.0),
            pixel_w: 800,
            pixel_h: 600,
        };
        let regions = [
            SnipRect::new(10.0, 10.0, 20.0, 10.0),
            SnipRect::new(50.0, 40.0, 30.0, 20.0),
        ];
        let mut index = 0;
        let port = RecordingPort::default();
        let snip = settings(&save_dir);
        let error = capture_and_commit(
            &display,
            &regions,
            |_| {
                index += 1;
                if index == 2 {
                    Err("第二块抓屏失败".to_string())
                } else {
                    Ok(captured(40, 20, Rgba::new(255, 0, 0, 255)))
                }
            },
            &snip,
            None,
            1_704_135_845_000,
            &port,
            None,
        )
        .expect_err("第二块失败应整体失败");
        assert!(error.contains("第二块抓屏失败"));
        assert!(!save_dir.exists(), "失败不落盘、不建目录");
        assert!(port.written.lock().expect("测试锁").is_empty());
        // 少于 2 个 / 越界裁剪后不足 2 个都拒绝。
        assert!(capture_and_commit(
            &display,
            &[SnipRect::new(10.0, 10.0, 20.0, 10.0)],
            |_| Ok(captured(1, 1, Rgba::new(0, 0, 0, 255))),
            &snip,
            None,
            0,
            &port,
            None,
        )
        .is_err());
        let _ = fs::remove_dir_all(&save_dir);
    }
}
