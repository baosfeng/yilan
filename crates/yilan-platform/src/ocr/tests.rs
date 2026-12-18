//! OCR 平台层单测：错误分支、边界图、真机自检探针。
//!
//! 真机探针（`#[ignore]`）：
//! `YILAN_OCR_PNG=/tmp/sample.png cargo test -p yilan-platform ocr_selftest -- --ignored --nocapture`

use std::path::{Path, PathBuf};

use yilan_core::ocr::{EffectiveOcrOptions, OcrError, OcrOptions};

use super::*;

fn temp_path(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!("yilan-ocr-{tag}-{nanos}.png"))
}

#[test]
fn unsupported_stub_reports_error_instead_of_panicking() {
    let error =
        unsupported::recognize_data(&[0u8; 8], 1, 2, &EffectiveOcrOptions::default()).unwrap_err();
    assert_eq!(error, OcrError::Unsupported);
    assert!(error.to_string().contains("不支持"), "{}", error);
}

#[test]
fn invalid_scale_is_rejected_before_platform_dispatch() {
    let options = OcrOptions {
        scale: Some(3),
        ..Default::default()
    };
    let error = recognize_rgba_with(&[0u8; 16], 2, 2, &options).unwrap_err();
    assert!(matches!(error, OcrError::InvalidOption(_)), "{error:?}");
    // 路径入口也先校验选项，不读文件。
    let error = recognize_png_with(temp_path("never-created"), &options).unwrap_err();
    assert!(matches!(error, OcrError::InvalidOption(_)), "{error:?}");
}

#[test]
fn missing_file_is_io_error() {
    let path = temp_path("missing");
    let error = recognize_png(&path).unwrap_err();
    assert!(matches!(error, OcrError::Io(_)), "{error:?}");
}

#[test]
fn non_image_file_is_decode_error() {
    let path = temp_path("not-image");
    std::fs::write(&path, b"definitely not a png").unwrap();
    let error = recognize_png(&path).unwrap_err();
    assert!(matches!(error, OcrError::Decode(_)), "{error:?}");
    let _ = std::fs::remove_file(&path);
}

#[test]
fn rgba_buffer_is_validated_before_recognition() {
    // 长度不符 / 零尺寸都在平台分派之前就拒掉，跨平台都能断言。
    assert!(matches!(
        recognize_rgba(&[0u8; 10], 2, 2),
        Err(OcrError::Decode(_))
    ));
    assert!(matches!(
        recognize_rgba(&[], 0, 0),
        Err(OcrError::Decode(_))
    ));
}

#[cfg(target_os = "macos")]
mod real_machine {
    use super::*;
    use image::{ImageFormat, Rgba, RgbaImage};

    fn save(image: &RgbaImage) -> PathBuf {
        let path = temp_path("fixture");
        image.save_with_format(&path, ImageFormat::Png).unwrap();
        path
    }

    #[test]
    fn solid_color_image_yields_no_blocks() {
        let path = save(&RgbaImage::from_pixel(64, 64, Rgba([201, 205, 211, 255])));
        let output = recognize_png(&path).expect("纯色图不该报错");
        assert!(output.blocks.is_empty(), "{:?}", output.blocks);
        assert_eq!(output.text, "");
        assert_eq!((output.width, output.height), (64, 64));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn noise_and_tiny_images_do_not_panic() {
        let mut noise = RgbaImage::new(96, 96);
        for (index, pixel) in noise.pixels_mut().enumerate() {
            let seed = (index as u32).wrapping_mul(2_654_435_761) >> 8;
            *pixel = Rgba([(seed & 0xFF) as u8, ((seed >> 8) & 0xFF) as u8, 0, 255]);
        }
        let path = save(&noise);
        let output = recognize_png(&path).expect("噪声图不该报错");
        // 纯噪声不该识别出成段文字；允许极少数误报块，但不能 panic。
        println!("noise blocks = {}", output.blocks.len());
        assert!(output.blocks.is_empty(), "{:?}", output.blocks);
        let _ = std::fs::remove_file(&path);

        let path = save(&RgbaImage::from_pixel(1, 1, Rgba([255, 255, 255, 255])));
        assert!(recognize_png(&path).is_ok(), "1×1 图不该 panic");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn rgba_path_matches_png_path() {
        let image = RgbaImage::from_pixel(80, 40, Rgba([250, 250, 250, 255]));
        let path = save(&image);
        let from_png = recognize_png(&path).unwrap();
        let from_rgba = recognize_rgba(image.as_raw(), 80, 40).unwrap();
        assert_eq!(from_png.text, from_rgba.text);
        assert_eq!(
            (from_png.width, from_png.height),
            (from_rgba.width, from_rgba.height)
        );
        // 2x 放大 + 单行：宽高仍是原图，纯色图仍无文字块。
        let options = OcrOptions {
            scale: Some(2),
            single_line: Some(true),
            ..Default::default()
        };
        let scaled = recognize_png_with(&path, &options).unwrap();
        assert_eq!((scaled.width, scaled.height), (80, 40));
        assert!(scaled.blocks.is_empty(), "{:?}", scaled.blocks);
        let _ = std::fs::remove_file(&path);
    }
}

/// 真机探针：对一张真实截图跑识别 + 隐私候选，把原始 JSON 打到 stdout。
#[test]
#[ignore = "需要真实截图，手动带 YILAN_OCR_PNG 跑"]
fn ocr_selftest_probe() {
    let Ok(raw_path) = std::env::var("YILAN_OCR_PNG") else {
        eprintln!("未设置 YILAN_OCR_PNG，跳过");
        return;
    };
    let path = Path::new(&raw_path);
    let output = recognize_png(path).expect("识别失败");
    println!("== ocr ==");
    println!("{}", serde_json::to_string_pretty(&output).unwrap());
    println!("== privacy ==");
    let candidates = output.privacy_candidates();
    println!("{}", serde_json::to_string_pretty(&candidates).unwrap());
    println!(
        "{}",
        serde_json::to_string_pretty(&yilan_core::ocr::privacy::counts(&candidates)).unwrap()
    );
}

/// 真机选项探针：同一张图跑默认 / 2x / 单行，打印块数、换行与条码。
#[test]
#[ignore = "需要真实截图，手动带 YILAN_OCR_PNG 跑"]
fn ocr_options_selftest_probe() {
    let Ok(raw_path) = std::env::var("YILAN_OCR_PNG") else {
        eprintln!("未设置 YILAN_OCR_PNG，跳过");
        return;
    };
    let path = Path::new(&raw_path);
    let base = recognize_png(path).expect("识别失败");
    let scaled = recognize_png_with(
        path,
        &OcrOptions {
            scale: Some(2),
            ..Default::default()
        },
    )
    .expect("2x 识别失败");
    let single = recognize_png_with(
        path,
        &OcrOptions {
            single_line: Some(true),
            ..Default::default()
        },
    )
    .expect("单行识别失败");
    println!(
        "base_blocks={} scaled_blocks={} base_has_newline={} single_has_newline={} barcodes={}",
        base.blocks.len(),
        scaled.blocks.len(),
        base.text.contains('\n'),
        single.text.contains('\n'),
        serde_json::to_string(&base.barcodes).unwrap()
    );
    println!("single_text={}", single.text);
}
