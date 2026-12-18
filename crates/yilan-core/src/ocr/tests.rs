//! OCR 纯逻辑单测：坐标换算、归行、拼文本、错误分支。

use super::*;

mod privacy;

fn raw(text: &str, confidence: f32, x: f64, y: f64, w: f64, h: f64) -> RawBlock {
    RawBlock {
        text: text.to_string(),
        confidence,
        bbox: NormRect::new(x, y, w, h),
    }
}

fn assert_close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-6, "{actual} != {expected}");
}

#[test]
fn to_pixel_flips_vertical_axis() {
    // Vision 原点左下：y=0.5、h=0.1 的块，图上边 = (1 - 0.6) * 500 = 200。
    let rect = NormRect::new(0.5, 0.5, 0.25, 0.1);
    let pixel = rect.to_pixel(1000, 500);
    assert_eq!(
        pixel,
        PixelRect {
            x: 500,
            y: 200,
            w: 250,
            h: 50
        }
    );

    // 贴底的块翻到图片最下面。
    let bottom = NormRect::new(0.0, 0.0, 1.0, 0.1).to_pixel(200, 100);
    assert_eq!(
        bottom,
        PixelRect {
            x: 0,
            y: 90,
            w: 200,
            h: 10
        }
    );

    // 贴顶的块翻到 y=0。
    let top = NormRect::new(0.0, 0.9, 1.0, 0.1).to_pixel(200, 100);
    assert_eq!(
        top,
        PixelRect {
            x: 0,
            y: 0,
            w: 200,
            h: 10
        }
    );
}

#[test]
fn to_pixel_clamps_and_keeps_neighbours_adjacent() {
    let out_of_range = NormRect::new(-0.5, -0.5, 3.0, 3.0).to_pixel(100, 100);
    assert_eq!(
        out_of_range,
        PixelRect {
            x: 0,
            y: 0,
            w: 100,
            h: 100
        }
    );

    // 左右相邻两块四边分别取整后正好拼接，不重叠、不留缝。
    let left = NormRect::new(0.0, 0.0, 0.3333, 0.2).to_pixel(300, 300);
    let right = NormRect::new(0.3333, 0.0, 0.3334, 0.2).to_pixel(300, 300);
    assert_eq!(left.x + left.w, right.x);

    // 零尺寸 / NaN 不 panic，退化为 0 宽 0 高。
    let zero = NormRect::new(0.5, 0.5, 0.0, 0.0).to_pixel(100, 100);
    assert_eq!((zero.w, zero.h), (0, 0));
    let nan = NormRect::new(f64::NAN, 0.5, 0.1, 0.1).to_pixel(100, 100);
    assert_eq!(nan.x, 0);
}

#[test]
fn assemble_drops_blank_and_low_confidence_blocks() {
    let output = OcrOutput::assemble(
        100,
        100,
        vec![
            raw("   ", 0.9, 0.1, 0.8, 0.2, 0.1),
            raw("noise", 0.01, 0.1, 0.6, 0.2, 0.1),
            raw("保留", 0.95, 0.1, 0.8, 0.2, 0.1),
        ],
    );
    assert_eq!(output.blocks.len(), 1);
    assert_eq!(output.blocks[0].text, "保留");
    assert_eq!(output.text, "保留");
}

#[test]
fn assemble_orders_rows_then_columns_and_numbers_lines() {
    // 第二行先塞进来，验证按 y 归行而不是按输入顺序。
    let output = OcrOutput::assemble(
        1000,
        1000,
        vec![
            raw("第二行", 0.9, 0.10, 0.10, 0.20, 0.05),
            raw("右下", 0.9, 0.55, 0.80, 0.20, 0.05),
            raw("左上", 0.9, 0.10, 0.80, 0.20, 0.05),
        ],
    );
    let texts: Vec<&str> = output.blocks.iter().map(|b| b.text.as_str()).collect();
    assert_eq!(texts, ["左上", "右下", "第二行"]);
    assert_eq!(output.blocks[0].line, 0);
    assert_eq!(output.blocks[1].line, 0);
    assert_eq!(output.blocks[2].line, 1);
    // 两侧都是全角字符时不补空格。
    assert_eq!(output.text, "左上右下\n第二行");
}

#[test]
fn assemble_skips_space_between_wide_characters() {
    let output = OcrOutput::assemble(
        1000,
        1000,
        vec![
            raw("中文", 0.9, 0.1, 0.8, 0.1, 0.05),
            raw("继续", 0.9, 0.25, 0.8, 0.1, 0.05),
            raw("ASCII", 0.9, 0.4, 0.8, 0.1, 0.05),
            raw("words", 0.9, 0.55, 0.8, 0.1, 0.05),
        ],
    );
    // 中文相邻不补空格；两侧都是 ASCII 才补。
    assert_eq!(output.text, "中文继续ASCII words");
}

#[test]
fn assemble_handles_empty_and_single_pixel_images() {
    let empty = OcrOutput::assemble(64, 64, vec![]);
    assert!(empty.is_empty());
    assert_eq!(empty.text, "");
    assert_eq!((empty.width, empty.height), (64, 64));

    // 0×0 图（解码后宽高为 0）不 panic，框退化为 0。
    let degenerate = OcrOutput::assemble(0, 0, vec![raw("x", 0.9, 0.1, 0.1, 0.2, 0.2)]);
    assert_eq!(
        degenerate.blocks[0].pixel,
        PixelRect {
            x: 0,
            y: 0,
            w: 0,
            h: 0
        }
    );
}

#[test]
fn assemble_vertical_overlap_groups_same_line() {
    // 同一行两块高度差 2 倍，纵向重叠仍有 100%，必须归为一行。
    let output = OcrOutput::assemble(
        1000,
        1000,
        vec![
            raw("大", 0.9, 0.1, 0.80, 0.1, 0.10),
            raw("小", 0.9, 0.3, 0.82, 0.1, 0.05),
        ],
    );
    assert_eq!(output.blocks[0].line, output.blocks[1].line);
    assert_eq!(output.text, "大小");
}

#[test]
fn error_variants_all_render_and_are_not_silent() {
    for error in [
        OcrError::Unsupported,
        OcrError::Io("no such file".to_string()),
        OcrError::Decode("unsupported format".to_string()),
        OcrError::Failed("vision error".to_string()),
        OcrError::InvalidOption("scale".to_string()),
    ] {
        let text = error.to_string();
        assert!(!text.is_empty(), "错误文案不能为空");
        assert!(
            text.contains("失败") || text.contains("不支持") || text.contains("："),
            "{text}"
        );
    }
    assert!(OcrError::Unsupported.to_string().contains("不支持"));
}

#[test]
fn privacy_candidates_come_from_output_blocks() {
    let output = OcrOutput::assemble(
        200,
        200,
        vec![raw("电话 13800138000", 0.9, 0.1, 0.5, 0.5, 0.1)],
    );
    let candidates = output.privacy_candidates();
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0].text, "13800138000");
    assert_eq!(candidates[0].pixel, output.blocks[0].pixel);
}

#[test]
fn reading_order_is_stable_for_shared_baseline() {
    let mut first = OcrOutput::assemble(
        500,
        500,
        vec![
            raw("b", 0.9, 0.5, 0.5, 0.1, 0.05),
            raw("a", 0.9, 0.1, 0.5, 0.1, 0.05),
        ],
    );
    let order: Vec<String> = first.blocks.iter().map(|b| b.text.clone()).collect();
    assert_eq!(order, ["a", "b"]);
    assert_close(first.blocks[0].bbox.x, 0.1);
    first.blocks.reverse();
    let second = OcrOutput::assemble(
        500,
        500,
        vec![
            raw("b", 0.9, 0.5, 0.5, 0.1, 0.05),
            raw("a", 0.9, 0.1, 0.5, 0.1, 0.05),
        ],
    );
    assert_eq!(second.text, "a b");
}

#[test]
fn options_default_to_legacy_behavior() {
    let effective = OcrOptions::default().effective().unwrap();
    assert_eq!(effective, EffectiveOcrOptions::default());
    assert_eq!(effective.languages, ["zh-Hans", "en-US"]);
    assert_eq!(effective.scale, 1);
    assert!(!effective.single_line);
}

#[test]
fn options_parse_camel_case_validate_scale_and_trim_languages() {
    let parsed: OcrOptions =
        serde_json::from_str(r#"{"languages":["  ja-JP ",""],"scale":2,"singleLine":true}"#)
            .unwrap();
    let effective = parsed.effective().unwrap();
    assert_eq!(effective.languages, ["ja-JP"]);
    assert_eq!(effective.scale, 2);
    assert!(effective.single_line);

    // 空列表 / 全空白 → 回落默认语言。
    let empty = OcrOptions {
        languages: Some(vec!["   ".to_string()]),
        ..Default::default()
    }
    .effective()
    .unwrap();
    assert_eq!(empty.languages, ["zh-Hans", "en-US"]);

    // 倍率只接受 1 / 2。
    let error = OcrOptions {
        scale: Some(3),
        ..Default::default()
    }
    .effective()
    .unwrap_err();
    assert!(matches!(error, OcrError::InvalidOption(_)), "{error:?}");
    assert!(error.to_string().contains("倍率"), "{error}");
}

#[test]
fn single_line_merges_text_and_keeps_block_lines() {
    let mut output = OcrOutput::assemble(
        400,
        400,
        vec![
            raw("第一行", 0.9, 0.1, 0.8, 0.4, 0.1),
            raw("second", 0.9, 0.1, 0.5, 0.4, 0.1),
            raw("第三行", 0.9, 0.1, 0.2, 0.4, 0.1),
        ],
    );
    assert_eq!(output.text, "第一行\nsecond\n第三行");
    let lines: Vec<u32> = output.blocks.iter().map(|block| block.line).collect();
    output.apply_single_line();
    assert_eq!(output.text, "第一行second第三行");
    assert!(!output.text.contains('\n'));
    assert_eq!(
        output
            .blocks
            .iter()
            .map(|block| block.line)
            .collect::<Vec<u32>>(),
        lines
    );
}

#[test]
fn old_json_without_barcodes_deserializes_and_empty_payload_is_dropped() {
    let legacy = r#"{"width":10,"height":20,"blocks":[],"text":"hi"}"#;
    let output: OcrOutput = serde_json::from_str(legacy).unwrap();
    assert!(output.barcodes.is_empty());
    assert_eq!(output.text, "hi");

    let qr_bbox = NormRect::new(0.1, 0.2, 0.3, 0.3);
    let with = output.with_barcodes(vec![
        Barcode {
            payload: "https://example.com/a".to_string(),
            symbology: "VNBarcodeSymbologyQR".to_string(),
            bbox: qr_bbox,
        },
        Barcode {
            payload: "   ".to_string(),
            symbology: "VNBarcodeSymbologyQR".to_string(),
            bbox: qr_bbox,
        },
    ]);
    assert_eq!(with.barcodes.len(), 1);
    assert_eq!(with.barcodes[0].payload, "https://example.com/a");
    assert_eq!(with.barcodes[0].bbox, qr_bbox);
    let json = serde_json::to_string(&with).unwrap();
    assert!(json.contains("\"barcodes\""), "{json}");
    let back: OcrOutput = serde_json::from_str(&json).unwrap();
    assert_eq!(back, with);
}
