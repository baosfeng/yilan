//! OCR 平台能力：macOS Vision 本地识别（`VNRecognizeTextRequest`），不外传图片。
//!
//! 只做「图片 → 文本块」，不做业务编排：结果结构、坐标换算、归行与隐私候选都在
//! `yilan-core::ocr`；这里负责把图片喂给系统框架并原样交回 `RawBlock`。
//!
//! 非 macOS 一律返回 [`OcrError::Unsupported`]，不 panic、不返回假数据。

use std::path::Path;

use yilan_core::ocr::{EffectiveOcrOptions, OcrError, OcrOptions, OcrOutput};

// 非 macOS 才走它；macOS 上也参与编译，保证「不支持」分支始终被类型检查与单测覆盖。
#[allow(dead_code)]
mod unsupported;
#[cfg(target_os = "macos")]
mod vision;

#[cfg(test)]
mod tests;

/// 识别本地 PNG / JPEG 图片。尺寸只读文件头，不解码整幅图。
pub fn recognize_png(path: impl AsRef<Path>) -> Result<OcrOutput, OcrError> {
    recognize_png_with(path, &OcrOptions::default())
}

/// 带选项的 PNG / JPEG 识别；`OcrOptions::default()` 与 [`recognize_png`] 完全一致。
pub fn recognize_png_with(
    path: impl AsRef<Path>,
    options: &OcrOptions,
) -> Result<OcrOutput, OcrError> {
    let effective = options.effective()?;
    let path = path.as_ref();
    let bytes =
        std::fs::read(path).map_err(|err| OcrError::Io(format!("{}：{err}", path.display())))?;
    let (width, height) =
        image::image_dimensions(path).map_err(|err| OcrError::Decode(err.to_string()))?;
    recognize_data(&bytes, width, height, &effective)
}

/// 识别内存里的 RGBA8 缓冲（覆盖层/合成器直接给像素时用）。
///
/// 传入前请保证 `rgba.len() == width * height * 4`；这里会重编码成无损 PNG 再交给 Vision，
/// 免去手工构造 CGImage，也不会把图片写到磁盘。
pub fn recognize_rgba(rgba: &[u8], width: u32, height: u32) -> Result<OcrOutput, OcrError> {
    recognize_rgba_with(rgba, width, height, &OcrOptions::default())
}

/// 带选项的 RGBA8 识别；默认选项与 [`recognize_rgba`] 完全一致。
pub fn recognize_rgba_with(
    rgba: &[u8],
    width: u32,
    height: u32,
    options: &OcrOptions,
) -> Result<OcrOutput, OcrError> {
    let effective = options.effective()?;
    if width == 0 || height == 0 {
        return Err(OcrError::Decode("图片宽或高为 0".to_string()));
    }
    let expected = width as usize * height as usize * 4;
    if rgba.len() != expected {
        return Err(OcrError::Decode(format!(
            "RGBA 缓冲长度不符：期望 {expected} 字节，实际 {}",
            rgba.len()
        )));
    }
    let encoded = encode_png(rgba, width, height)?;
    recognize_data(&encoded, width, height, &effective)
}

/// 可用最小边长：Vision 对 1×1 这类退化尺寸会直接报错，而它本来也不可能有文字。
const MIN_USABLE_SIDE: u32 = 8;

/// 已编码图片字节 → 文本块。空图 / 零尺寸判解码失败；退化尺寸按「无文字」返回空结果。
fn recognize_data(
    data: &[u8],
    width: u32,
    height: u32,
    options: &EffectiveOcrOptions,
) -> Result<OcrOutput, OcrError> {
    if data.is_empty() || width == 0 || height == 0 {
        return Err(OcrError::Decode("图片为空或尺寸为 0".to_string()));
    }
    if width < MIN_USABLE_SIDE || height < MIN_USABLE_SIDE {
        return Ok(OcrOutput::empty(width, height));
    }
    // 倍率只在平台层做：放大后的图交 Vision，返回宽高仍是原图（归一化框无需换算）。
    let scaled = if options.scale == 2 {
        Some(upscale_png(data, width, height)?)
    } else {
        None
    };
    let input = scaled.as_deref().unwrap_or(data);
    #[cfg(target_os = "macos")]
    let mut output = vision::recognize_data(input, width, height, options)?;
    #[cfg(not(target_os = "macos"))]
    let mut output = unsupported::recognize_data(input, width, height, options)?;
    if options.single_line {
        output.apply_single_line();
    }
    Ok(output)
}

/// 2x 放大：解码 → Lanczos3 → RGBA8 无损 PNG。
fn upscale_png(data: &[u8], width: u32, height: u32) -> Result<Vec<u8>, OcrError> {
    let decoded = image::load_from_memory(data)
        .map_err(|err| OcrError::Decode(format!("放大前解码失败：{err}")))?;
    let (target_w, target_h) = (width * 2, height * 2);
    let resized = decoded
        .resize_exact(target_w, target_h, image::imageops::FilterType::Lanczos3)
        .to_rgba8();
    encode_png(resized.as_raw(), target_w, target_h)
}

/// RGBA8 → PNG（无损，Vision 由 ImageIO 解码）。
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn encode_png(rgba: &[u8], width: u32, height: u32) -> Result<Vec<u8>, OcrError> {
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    use image::{ExtendedColorType, ImageEncoder};

    let mut out = Vec::new();
    PngEncoder::new_with_quality(&mut out, CompressionType::Fast, FilterType::Sub)
        .write_image(rgba, width, height, ExtendedColorType::Rgba8)
        .map_err(|err| OcrError::Decode(format!("重编码 PNG 失败：{err}")))?;
    Ok(out)
}
