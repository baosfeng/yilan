//! 历史输出工具（M16.4）：多图合并 / 旋转缩放 → 另存为新历史条目（不覆盖原图）。
//!
//! 纯计划在 yilan-core snip::{combine,transform}；这里做像素合成、落盘与历史写入。
//! 复用 export::save_selection_output 的命名 / 格式 / 输出预设规则，不写剪贴板。

use std::collections::HashSet;
use std::fs;
use std::path::Path;

use serde::Serialize;
use tauri::AppHandle;
use yilan_core::settings2::SnipSettings;
use yilan_core::snip::annotation::Rgba;
use yilan_core::snip::beautify;
use yilan_core::snip::combine::{self, CombineLayout, CombineOptions, CombinePlan};
use yilan_core::snip::history::{AnnotationSidecar, RectJson, SnipHistoryEntry, SIDECAR_VERSION};
use yilan_core::snip::pin_image::RgbaBuffer;
use yilan_core::snip::transform::{self, TransformPlan};
use yilan_core::snip::OutputStyle;
use yilan_platform::snip::compose::Bitmap;

use super::export;
use super::history_store::{self, HistoryStore};

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryOutputDto {
    pub history_id: String,
    pub path: String,
    pub pixel_w: u32,
    pub pixel_h: u32,
    pub bytes: usize,
    pub scale: f64,
    pub mode: String,
}

fn resolve_background(override_color: Option<&str>, snip: &SnipSettings) -> Result<Rgba, String> {
    let text = override_color.map(str::trim).unwrap_or("");
    if !text.is_empty() {
        return Rgba::from_hex(text)
            .ok_or_else(|| format!("背景色格式无效：{text}（应为 #RRGGBB）"));
    }
    let fallback = Rgba::from_hex(beautify::DEFAULT_BACKGROUND)
        .unwrap_or_else(|| Rgba::new(242, 242, 247, 255));
    Ok(Rgba::from_hex(&snip.output_background).unwrap_or(fallback))
}

/// 把每张原图拷贝到计划落点（逐行复制 RGBA，不混 alpha）；画布先铺不透明背景。
fn compose_canvas(bitmaps: &[Bitmap], plan: &CombinePlan, background: Rgba) -> Vec<u8> {
    let width = plan.output_w as usize;
    let height = plan.output_h as usize;
    let mut canvas = vec![0u8; width * height * 4];
    for pixel in canvas.as_chunks_mut::<4>().0 {
        pixel.copy_from_slice(&[background.r, background.g, background.b, 255]);
    }
    for (bitmap, spot) in bitmaps.iter().zip(&plan.placements) {
        let row_bytes = spot.w as usize * 4;
        let source = bitmap.rgba();
        for row in 0..spot.h as usize {
            let src = row * row_bytes;
            let dst = ((spot.y as usize + row) * width + spot.x as usize) * 4;
            canvas[dst..dst + row_bytes].copy_from_slice(&source[src..src + row_bytes]);
        }
    }
    canvas
}

fn rotate_bitmap(bitmap: &Bitmap, plan: TransformPlan) -> Result<Bitmap, String> {
    if plan.rotate == 0 {
        return Ok(bitmap.clone());
    }
    let mut buffer = RgbaBuffer::new(bitmap.width(), bitmap.height(), bitmap.rgba().to_vec());
    for _ in 0..(plan.rotate / 90) {
        buffer = buffer.rotated_cw();
    }
    Bitmap::from_rgba(buffer.pixels, buffer.width, buffer.height)
        .map_err(|error| format!("旋转失败：{}", error.message()))
}

/// 合并：读取每条历史原图 → core 计划 → 合成 → 走公共保存出口 → 新历史条目。
pub fn combine_impl(
    store: &HistoryStore,
    snip: &SnipSettings,
    ids: &[String],
    layout: CombineLayout,
    gap: Option<i64>,
    background: Option<&str>,
    timestamp_ms: i64,
) -> Result<HistoryOutputDto, String> {
    if ids.len() < 2 {
        return Err("至少选择两张截图进行合并".to_string());
    }
    if ids.len() > combine::MAX_COMBINE_IMAGES {
        return Err(format!(
            "一次最多合并 {} 张截图",
            combine::MAX_COMBINE_IMAGES
        ));
    }
    let mut seen = HashSet::new();
    for id in ids {
        if !seen.insert(id.as_str()) {
            return Err(format!("不能重复选择同一张截图：{id}"));
        }
    }
    let mut bitmaps = Vec::with_capacity(ids.len());
    for id in ids {
        let entry = store
            .entry(id)
            .ok_or_else(|| format!("历史条目不存在：{id}"))?;
        let bytes = store
            .read_asset(&entry.original_path)
            .ok_or_else(|| format!("原图缺失，无法合并：{id}"))?;
        let bitmap = Bitmap::from_png(&bytes)
            .map_err(|error| format!("原图损坏，无法合并（{id}）：{}", error.message()))?;
        bitmaps.push(bitmap);
    }
    let sizes: Vec<(u32, u32)> = bitmaps.iter().map(|b| (b.width(), b.height())).collect();
    let color = resolve_background(background, snip)?;
    let options = CombineOptions::new(layout, gap.unwrap_or(combine::DEFAULT_GAP as i64), color);
    let plan = combine::plan(&sizes, options)?;
    let rgba = compose_canvas(&bitmaps, &plan, options.background);
    let (work_w, work_h) = (plan.output_w, plan.output_h);
    let composed = Bitmap::from_rgba(rgba, work_w, work_h).map_err(|error| error.message())?;
    let png = composed.to_png().map_err(|error| error.message())?;
    save_derived(store, snip, &png, work_w, work_h, timestamp_ms, "combine")
}

/// 旋转 / 缩放：对单条历史原图先旋转再缩放 → 新历史条目（不覆盖原图）。
pub fn transform_impl(
    store: &HistoryStore,
    snip: &SnipSettings,
    id: &str,
    rotate: Option<i32>,
    scale_percent: Option<i64>,
    timestamp_ms: i64,
) -> Result<HistoryOutputDto, String> {
    let entry = store
        .entry(id)
        .ok_or_else(|| format!("历史条目不存在：{id}"))?;
    let bytes = store
        .read_asset(&entry.original_path)
        .ok_or_else(|| format!("原图缺失，无法变换：{id}"))?;
    let bitmap = Bitmap::from_png(&bytes)
        .map_err(|error| format!("原图损坏，无法变换（{id}）：{}", error.message()))?;
    let plan = transform::plan_transform(
        bitmap.width(),
        bitmap.height(),
        rotate.unwrap_or(0),
        scale_percent.unwrap_or(transform::DEFAULT_SCALE_PERCENT as i64),
    )?;
    if plan.rotate == 0 && plan.scale_percent == transform::DEFAULT_SCALE_PERCENT {
        return Err("未指定旋转或缩放".to_string());
    }
    let rotated = rotate_bitmap(&bitmap, plan)?;
    let scaled = rotated.resized(plan.output_w, plan.output_h);
    let png = scaled.to_png().map_err(|error| error.message())?;
    save_derived(
        store,
        snip,
        &png,
        plan.output_w,
        plan.output_h,
        timestamp_ms,
        "transform",
    )
}

/// 公共保存出口：复用 save_selection_output 的预设 / 格式 / 命名，成功后写新历史条目。
fn save_derived(
    store: &HistoryStore,
    snip: &SnipSettings,
    png: &[u8],
    work_w: u32,
    work_h: u32,
    timestamp_ms: i64,
    mode: &str,
) -> Result<HistoryOutputDto, String> {
    let exported = export::save_selection_output(png, 1.0, snip, None, timestamp_ms, None)?;
    let path = exported.path.to_string_lossy().into_owned();
    let file = store.load();
    let id = file.next_id(timestamp_ms, &[]);
    let selection = RectJson {
        x: 0.0,
        y: 0.0,
        w: work_w as f64,
        h: work_h as f64,
    };
    let sidecar = AnnotationSidecar {
        version: SIDECAR_VERSION,
        annotations: Vec::new(),
        selection,
        crop: selection,
        scale: 1.0,
    };
    let style = OutputStyle::from_parts(&snip.output_preset, &snip.output_background);
    let entry = SnipHistoryEntry {
        id: id.clone(),
        created_at: timestamp_ms,
        width: work_w as f64,
        height: work_h as f64,
        pixel_width: exported.pixel_w,
        pixel_height: exported.pixel_h,
        original_path: HistoryStore::rel_original(&id),
        output_path: path.clone(),
        thumbnail_path: HistoryStore::rel_thumbnail(&id),
        sidecar_path: HistoryStore::rel_sidecar(&id),
        selection,
        crop: selection,
        scale: 1.0,
        display_id: 0,
        mode: mode.to_string(),
        format: export::format_label(yilan_core::snip::SnipFormat::from_path(&path)).to_string(),
        preset: style.preset.slug().to_string(),
        annotation_count: 0,
    };
    let limit = snip.history_limit.clamp(1, 20) as usize;
    let written = sidecar
        .to_json_pretty()
        .and_then(|json| store.push_with_assets(entry.clone(), png, &json, limit));
    if let Err(error) = written {
        let _ = fs::remove_file(&exported.path);
        store.remove_assets(&entry);
        return Err(format!("写入历史失败：{error}"));
    }
    Ok(HistoryOutputDto {
        history_id: id,
        path,
        pixel_w: exported.pixel_w,
        pixel_h: exported.pixel_h,
        bytes: exported.bytes,
        scale: exported.scale,
        mode: mode.to_string(),
    })
}

/// 多图合并 IPC：ids 顺序即排版顺序；layout = vertical / horizontal / grid2。
#[tauri::command]
pub fn snip_combine_history(
    app: AppHandle,
    ids: Vec<String>,
    layout: String,
    gap: Option<i64>,
    background: Option<String>,
) -> Result<HistoryOutputDto, String> {
    let store = history_store::store().ok_or_else(|| "找不到配置目录".to_string())?;
    let parsed =
        CombineLayout::from_slug(&layout).ok_or_else(|| format!("未知合并布局：{layout}"))?;
    let snip = crate::settings::SettingsStore::new().current().snip;
    let output = combine_impl(
        &store,
        &snip,
        &ids,
        parsed,
        gap,
        background.as_deref(),
        history_store::now_ms(),
    )?;
    super::commands::notify_snip_captured(&app, Path::new(&output.path));
    Ok(output)
}

/// 旋转 / 缩放 IPC：rotate 为 90 的整数倍，scalePercent 10..=400；另存为新条目。
#[tauri::command]
pub fn snip_transform_history(
    app: AppHandle,
    id: String,
    rotate: Option<i32>,
    scale_percent: Option<i64>,
) -> Result<HistoryOutputDto, String> {
    let store = history_store::store().ok_or_else(|| "找不到配置目录".to_string())?;
    let snip = crate::settings::SettingsStore::new().current().snip;
    let output = transform_impl(
        &store,
        &snip,
        &id,
        rotate,
        scale_percent,
        history_store::now_ms(),
    )?;
    super::commands::notify_snip_captured(&app, Path::new(&output.path));
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snip::history_store::tests_support::{sample_entry, temp_store};

    fn save_dir(tag: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("yilan-output-save-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn settings(dir: &Path) -> SnipSettings {
        SnipSettings {
            quick_save_directory_path: dir.to_string_lossy().into_owned(),
            save_format: "png".to_string(),
            output_preset: "none".to_string(),
            history_limit: 20,
            ..SnipSettings::default()
        }
    }

    fn add_source(
        store: &HistoryStore,
        id: &str,
        created_at: i64,
        w: u32,
        h: u32,
        color: Rgba,
    ) -> Vec<u8> {
        let png = Bitmap::new(w, h, color).to_png().expect("png");
        let mut entry = sample_entry(
            id,
            created_at,
            RectJson {
                x: 0.0,
                y: 0.0,
                w: w as f64,
                h: h as f64,
            },
        );
        entry.width = w as f64;
        entry.height = h as f64;
        entry.pixel_width = w;
        entry.pixel_height = h;
        entry.scale = 1.0;
        let sidecar = AnnotationSidecar::default().to_json_pretty().expect("json");
        store
            .push_with_assets(entry, &png, &sidecar, 20)
            .expect("push");
        png
    }

    fn pixel(bitmap: &Bitmap, x: u32, y: u32) -> [u8; 4] {
        let p = bitmap.pixel(x, y).expect("pixel");
        [p.r, p.g, p.b, p.a]
    }

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|id| id.to_string()).collect()
    }

    #[test]
    fn combine_vertical_composes_pixels_and_saves_new_entry() {
        let store = temp_store("combine-basic");
        let dir = save_dir("combine-basic");
        let snip = settings(&dir);
        let red = Rgba::new(255, 0, 0, 255);
        let green = Rgba::new(0, 255, 0, 255);
        add_source(&store, "a", 100, 4, 2, red);
        add_source(&store, "b", 101, 2, 3, green);
        let before_a = store.read_asset(&HistoryStore::rel_original("a")).unwrap();
        let before_b = store.read_asset(&HistoryStore::rel_original("b")).unwrap();
        let dto = combine_impl(
            &store,
            &snip,
            &ids(&["a", "b"]),
            CombineLayout::Vertical,
            Some(2),
            Some("#0000FF"),
            5000,
        )
        .expect("combine");
        assert_eq!(dto.history_id, "5000-1");
        assert_eq!((dto.pixel_w, dto.pixel_h), (4, 7));
        assert_eq!(dto.mode, "combine");
        assert_eq!(dto.scale, 1.0);
        assert_eq!(dto.bytes, fs::metadata(&dto.path).unwrap().len() as usize);
        assert!(Path::new(&dto.path).is_file());
        assert!(Path::new(&dto.path)
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("Snipaste_"));
        // 新历史条目：mode / 空标注 / 尺寸；旧条目与原图不变
        let file = store.load();
        assert_eq!(file.entries.len(), 3);
        let entry = file.find("5000-1").expect("new entry");
        assert_eq!(entry.mode, "combine");
        assert_eq!(entry.annotation_count, 0);
        assert_eq!(entry.width, 4.0);
        assert_eq!(entry.height, 7.0);
        assert_eq!((entry.pixel_width, entry.pixel_height), (4, 7));
        assert_eq!(entry.scale, 1.0);
        assert_eq!(
            store.read_asset(&HistoryStore::rel_original("a")).unwrap(),
            before_a
        );
        assert_eq!(
            store.read_asset(&HistoryStore::rel_original("b")).unwrap(),
            before_b
        );
        // 像素校验：竖排居中、间距露出背景蓝色
        let original = Bitmap::from_png(&store.read_asset(&entry.original_path).unwrap()).unwrap();
        assert_eq!((original.width(), original.height()), (4, 7));
        assert_eq!(pixel(&original, 0, 0), [255, 0, 0, 255]);
        assert_eq!(pixel(&original, 0, 1), [255, 0, 0, 255]);
        assert_eq!(pixel(&original, 0, 2), [0, 0, 255, 255]);
        assert_eq!(pixel(&original, 1, 4), [0, 255, 0, 255]);
        assert_eq!(pixel(&original, 2, 4), [0, 255, 0, 255]);
        assert_eq!(pixel(&original, 0, 4), [0, 0, 255, 255]);
        assert_eq!(pixel(&original, 3, 6), [0, 0, 255, 255]);
        // 成品文件同尺寸同像素（preset=none）
        let output = Bitmap::from_png(&fs::read(&dto.path).unwrap()).unwrap();
        assert_eq!((output.width(), output.height()), (4, 7));
        assert_eq!(pixel(&output, 0, 0), [255, 0, 0, 255]);
        assert_eq!(pixel(&output, 1, 4), [0, 255, 0, 255]);
        let _ = fs::remove_dir_all(store.root());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn combine_errors_leave_no_new_entry_or_output() {
        let store = temp_store("combine-errors");
        let dir = save_dir("combine-errors");
        let snip = settings(&dir);
        add_source(&store, "a", 100, 4, 2, Rgba::new(1, 2, 3, 255));
        add_source(&store, "b", 101, 4, 2, Rgba::new(4, 5, 6, 255));
        let attempt = |list: &[&str], background: Option<&str>| {
            combine_impl(
                &store,
                &snip,
                &ids(list),
                CombineLayout::Horizontal,
                Some(0),
                background,
                6000,
            )
        };
        assert!(attempt(&["a", "missing"], None)
            .unwrap_err()
            .contains("历史条目不存在"));
        assert!(attempt(&["a", "a"], None).unwrap_err().contains("不能重复"));
        assert!(attempt(&["a"], None).unwrap_err().contains("至少选择两张"));
        assert!(attempt(&["a", "b"], Some("red"))
            .unwrap_err()
            .contains("背景色格式无效"));
        assert_eq!(store.load().entries.len(), 2);
        // 损坏原图
        let bad = store.resolve(&HistoryStore::rel_original("b")).unwrap();
        let good_bytes = fs::read(&bad).unwrap();
        fs::write(&bad, b"not-a-png").unwrap();
        assert!(attempt(&["a", "b"], None).unwrap_err().contains("原图损坏"));
        assert_eq!(store.load().entries.len(), 2);
        // 缺失原图
        fs::remove_file(&bad).unwrap();
        assert!(attempt(&["a", "b"], None).unwrap_err().contains("原图缺失"));
        assert_eq!(store.load().entries.len(), 2);
        // 全程没有写出任何成品
        assert!(!dir.exists() || fs::read_dir(&dir).unwrap().next().is_none());
        fs::write(&bad, good_bytes).unwrap();
        let _ = fs::remove_dir_all(store.root());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn transform_rotates_clockwise_and_swaps_axes() {
        let store = temp_store("transform-rotate");
        let dir = save_dir("transform-rotate");
        let snip = settings(&dir);
        let colors = [
            [255, 0, 0, 255],
            [0, 255, 0, 255],
            [0, 0, 255, 255],
            [255, 255, 255, 255],
            [255, 255, 0, 255],
            [0, 0, 0, 255],
        ];
        let mut rgba = Vec::new();
        for color in colors {
            rgba.extend_from_slice(&color);
        }
        let png = Bitmap::from_rgba(rgba, 2, 3).unwrap().to_png().unwrap();
        let mut entry = sample_entry(
            "src",
            100,
            RectJson {
                x: 0.0,
                y: 0.0,
                w: 2.0,
                h: 3.0,
            },
        );
        entry.scale = 1.0;
        entry.pixel_width = 2;
        entry.pixel_height = 3;
        entry.width = 2.0;
        entry.height = 3.0;
        store
            .push_with_assets(
                entry,
                &png,
                &AnnotationSidecar::default().to_json_pretty().unwrap(),
                20,
            )
            .unwrap();
        let dto = transform_impl(&store, &snip, "src", Some(90), None, 7000).expect("rotate");
        assert_eq!((dto.pixel_w, dto.pixel_h), (3, 2));
        assert_eq!(dto.mode, "transform");
        let file = store.load();
        assert_eq!(file.entries.len(), 2);
        let derived = file.find(&dto.history_id).expect("new entry");
        assert_eq!((derived.width, derived.height), (3.0, 2.0));
        assert_eq!((derived.pixel_width, derived.pixel_height), (3, 2));
        assert_eq!(derived.mode, "transform");
        assert_eq!(derived.annotation_count, 0);
        // 原图不变
        assert_eq!(
            store
                .read_asset(&HistoryStore::rel_original("src"))
                .unwrap(),
            png
        );
        // 顺时针 90°：(x,y) → (h-1-y, x)
        let out = Bitmap::from_png(&fs::read(&dto.path).unwrap()).unwrap();
        assert_eq!((out.width(), out.height()), (3, 2));
        assert_eq!(pixel(&out, 0, 0), [255, 255, 0, 255]); // 原 (0,2) 黄
        assert_eq!(pixel(&out, 2, 0), [255, 0, 0, 255]); // 原 (0,0) 红
        assert_eq!(pixel(&out, 0, 1), [0, 0, 0, 255]); // 原 (1,2) 黑
        assert_eq!(pixel(&out, 2, 1), [0, 255, 0, 255]); // 原 (1,0) 绿
        let _ = fs::remove_dir_all(store.root());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn transform_scales_clamps_and_rejects_identity_or_bad_input() {
        let store = temp_store("transform-scale");
        let dir = save_dir("transform-scale");
        let snip = settings(&dir);
        add_source(&store, "a", 100, 4, 2, Rgba::new(10, 20, 30, 255));
        let up = transform_impl(&store, &snip, "a", None, Some(200), 8000).expect("scale up");
        assert_eq!((up.pixel_w, up.pixel_h), (8, 4));
        let out = Bitmap::from_png(&fs::read(&up.path).unwrap()).unwrap();
        assert_eq!((out.width(), out.height()), (8, 4));
        assert_eq!(pixel(&out, 7, 3), [10, 20, 30, 255]);
        // 低于下限按 10%：4×2 → 1×1（四舍五入后至少 1px）
        let low = transform_impl(&store, &snip, "a", None, Some(1), 8001).expect("clamp low");
        assert_eq!((low.pixel_w, low.pixel_h), (1, 1));
        assert_eq!(low.history_id, "8001-1");
        // 未指定变换 / 非 90° 倍数 / 缺条目
        assert!(transform_impl(&store, &snip, "a", Some(0), Some(100), 8002)
            .unwrap_err()
            .contains("未指定旋转或缩放"));
        assert!(transform_impl(&store, &snip, "a", Some(45), None, 8002)
            .unwrap_err()
            .contains("90°"));
        assert!(transform_impl(&store, &snip, "nope", Some(90), None, 8002)
            .unwrap_err()
            .contains("历史条目不存在"));
        assert_eq!(store.load().entries.len(), 3);
        let _ = fs::remove_dir_all(store.root());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn derived_entry_keeps_work_size_while_output_applies_preset() {
        let store = temp_store("combine-preset");
        let dir = save_dir("combine-preset");
        let mut snip = settings(&dir);
        snip.output_preset = "padding".to_string();
        add_source(&store, "a", 100, 10, 8, Rgba::new(255, 0, 0, 255));
        add_source(&store, "b", 101, 10, 8, Rgba::new(255, 0, 0, 255));
        let dto = combine_impl(
            &store,
            &snip,
            &ids(&["a", "b"]),
            CombineLayout::Vertical,
            Some(0),
            None,
            9000,
        )
        .expect("combine with preset");
        let file = store.load();
        let derived = file.find(&dto.history_id).expect("derived");
        // 合并原图 10×16；padding 24×2 → 成品 58×64
        assert_eq!(derived.width, 10.0);
        assert_eq!(derived.height, 16.0);
        assert_eq!(derived.preset, "padding");
        assert_eq!((dto.pixel_w, dto.pixel_h), (58, 64));
        assert_eq!((derived.pixel_width, derived.pixel_height), (58, 64));
        let _ = fs::remove_dir_all(store.root());
        let _ = fs::remove_dir_all(&dir);
    }
}
