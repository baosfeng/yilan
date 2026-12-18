//! 标注合成：在 RGBA8 位图上执行 `yilan-core::snip::render` 的绘制指令。
//!
//! 全程 sRGB、不做色彩管理；alpha 用 source-over 混合，输出 RGBA8。
//! 文字用内置 5×7 点阵（ASCII 数字/字母可读，其它字符画占位框），
//! 不引入字体文件依赖；限制见报告「已知限制」。
//!
//! 分层：本文件是公开 API（位图、编解码、入口）；`raster` 放光栅化原语，
//! `text` 放点阵字形与文字绘制。

mod raster;
mod text;

use std::io::Cursor;

use image::{ImageFormat, RgbaImage};
use yilan_core::snip::annotation::{Annotation, Rgba};
use yilan_core::snip::geometry::{Point, Rect, Size};
use yilan_core::snip::render::{self, ComposeView};

/// 剪贴板最后一档 JPEG 质量（契约 §1.8）。
pub const JPEG_QUALITY: f32 = 0.85;
/// 模糊半径上限（px），防误传超大半径卡死。
pub const MAX_BLUR_RADIUS: f64 = 64.0;
/// 5×7 点阵行数。
pub(crate) const GLYPH_ROWS: usize = 7;
/// 5×7 点阵列数。
pub(crate) const GLYPH_COLS: usize = 5;

/// 合成失败原因（IPC 只取 `message()`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ComposeError {
    /// 底图解码失败。
    Decode(String),
    /// 编码失败。
    Encode(String),
    /// RGBA 字节数与宽高不匹配。
    SizeMismatch { expected: usize, actual: usize },
    /// 宽或高为 0。
    Empty,
}

impl ComposeError {
    pub fn message(&self) -> String {
        match self {
            Self::Decode(reason) => format!("解码底图失败：{reason}"),
            Self::Encode(reason) => format!("编码图片失败：{reason}"),
            Self::SizeMismatch { expected, actual } => {
                format!("RGBA 字节数不匹配：期望 {expected}，实际 {actual}")
            }
            Self::Empty => "图片宽高必须大于 0".to_string(),
        }
    }
}

impl std::fmt::Display for ComposeError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message())
    }
}

impl std::error::Error for ComposeError {}

/// 一张 RGBA8 位图（sRGB）。
#[derive(Clone, Debug)]
pub struct Bitmap {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

impl Bitmap {
    /// 纯色底图；宽高为 0 时按 1 处理。
    pub fn new(width: u32, height: u32, fill: Rgba) -> Self {
        let width = width.max(1);
        let height = height.max(1);
        let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
        for _ in 0..width as usize * height as usize {
            rgba.extend_from_slice(&[fill.r, fill.g, fill.b, fill.a]);
        }
        Self {
            width,
            height,
            rgba,
        }
    }

    /// 从 RGBA 字节构造并校验长度。
    pub fn from_rgba(rgba: Vec<u8>, width: u32, height: u32) -> Result<Self, ComposeError> {
        if width == 0 || height == 0 {
            return Err(ComposeError::Empty);
        }
        let expected = width as usize * height as usize * 4;
        if rgba.len() != expected {
            return Err(ComposeError::SizeMismatch {
                expected,
                actual: rgba.len(),
            });
        }
        Ok(Self {
            width,
            height,
            rgba,
        })
    }

    /// 解码图片字节（PNG/JPEG 等，按内容猜格式）→ RGBA8。
    pub fn from_png(bytes: &[u8]) -> Result<Self, ComposeError> {
        let image = image::load_from_memory(bytes)
            .map_err(|error| ComposeError::Decode(error.to_string()))?;
        let rgba = image.to_rgba8();
        let (width, height) = rgba.dimensions();
        Self::from_rgba(rgba.into_raw(), width, height)
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn rgba(&self) -> &[u8] {
        &self.rgba
    }

    /// 读单个像素；越界返回 None。
    pub fn pixel(&self, x: u32, y: u32) -> Option<Rgba> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let index = ((y * self.width + x) * 4) as usize;
        Some(Rgba::new(
            self.rgba[index],
            self.rgba[index + 1],
            self.rgba[index + 2],
            self.rgba[index + 3],
        ))
    }

    pub fn to_image(&self) -> RgbaImage {
        RgbaImage::from_raw(self.width, self.height, self.rgba.clone())
            .unwrap_or_else(|| RgbaImage::new(self.width, self.height))
    }

    /// 编码 PNG（无损，保留 alpha）。
    pub fn to_png(&self) -> Result<Vec<u8>, ComposeError> {
        let mut bytes = Vec::new();
        self.to_image()
            .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
            .map_err(|error| ComposeError::Encode(error.to_string()))?;
        Ok(bytes)
    }

    /// 编码 JPEG（无 alpha，质量 0.0–1.0）。
    pub fn to_jpeg(&self, quality: f32) -> Result<Vec<u8>, ComposeError> {
        let rgb = image::DynamicImage::ImageRgba8(self.to_image()).to_rgb8();
        let quality = (quality.clamp(0.0, 1.0) * 100.0).round() as u8;
        let mut bytes = Vec::new();
        let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, quality);
        encoder
            .encode(
                rgb.as_raw(),
                rgb.width(),
                rgb.height(),
                image::ExtendedColorType::Rgb8,
            )
            .map_err(|error| ComposeError::Encode(error.to_string()))?;
        Ok(bytes)
    }

    /// 按比例缩放（1x 档用）；结果至少 1px。
    pub fn resized_by(&self, factor: f64) -> Self {
        let factor = if factor.is_finite() && factor > 0.0 {
            factor
        } else {
            1.0
        };
        let width = ((self.width as f64 * factor).round() as u32).max(1);
        let height = ((self.height as f64 * factor).round() as u32).max(1);
        self.resized(width, height)
    }

    pub fn resized(&self, width: u32, height: u32) -> Self {
        let width = width.max(1);
        let height = height.max(1);
        if width == self.width && height == self.height {
            return self.clone();
        }
        let image = image::imageops::resize(
            &self.to_image(),
            width,
            height,
            image::imageops::FilterType::Triangle,
        );
        Self {
            width,
            height,
            rgba: image.into_raw(),
        }
    }

    /// 依次执行绘制指令（就地修改）。
    ///
    /// 放大镜需要未加标注的底图：单独调用时克隆自身作为源（与先加标注的结果无关）。
    pub fn apply(&mut self, commands: &[render::DrawCmd]) {
        let source = self.clone();
        self.apply_with_source(commands, &source);
    }

    /// 依次执行绘制指令；`source` 是未加任何标注的底图（放大镜从这里采样）。
    pub fn apply_with_source(&mut self, commands: &[render::DrawCmd], source: &Bitmap) {
        raster::apply(self, commands, source);
    }

    /// 裁一块（像素矩形）：越界夹到图内；完全在外返回 1×1 透明图。
    pub fn crop(&self, rect: Rect) -> Self {
        let Some((x0, y0, x1, y1)) = self.bounds(rect) else {
            return Self::new(1, 1, Rgba::new(0, 0, 0, 0));
        };
        let width = x1 - x0;
        let height = y1 - y0;
        let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
        for y in y0..y1 {
            let start = ((y * self.width + x0) * 4) as usize;
            let end = ((y * self.width + x1) * 4) as usize;
            rgba.extend_from_slice(&self.rgba[start..end]);
        }
        Self {
            width,
            height,
            rgba,
        }
    }
}

/// 底图 + 标注 → 新位图（不改底图）。
pub fn compose(
    background: &Bitmap,
    selection_origin: Point,
    scale: f64,
    annotations: &[Annotation],
) -> Bitmap {
    let view = ComposeView::new(
        selection_origin,
        scale,
        Size::new(background.width() as f64, background.height() as f64),
    );
    let mut output = background.clone();
    let commands = render::plan(annotations, view);
    output.apply_with_source(&commands, background);
    output
}

/// RGBA 字节 + 标注 → 新位图。
pub fn compose_rgba(
    rgba: Vec<u8>,
    width: u32,
    height: u32,
    selection_origin: Point,
    scale: f64,
    annotations: &[Annotation],
) -> Result<Bitmap, ComposeError> {
    Ok(compose(
        &Bitmap::from_rgba(rgba, width, height)?,
        selection_origin,
        scale,
        annotations,
    ))
}

/// 标准 base64（带 `=` 补位），供 IPC 直接回传 PNG 字节。
pub fn base64_encode(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut encoded = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let first = chunk[0] as u32;
        let second = chunk.get(1).copied().unwrap_or(0) as u32;
        let third = chunk.get(2).copied().unwrap_or(0) as u32;
        let combined = (first << 16) | (second << 8) | third;
        encoded.push(ALPHABET[(combined >> 18) as usize & 63] as char);
        encoded.push(ALPHABET[(combined >> 12) as usize & 63] as char);
        encoded.push(if chunk.len() > 1 {
            ALPHABET[(combined >> 6) as usize & 63] as char
        } else {
            '='
        });
        encoded.push(if chunk.len() > 2 {
            ALPHABET[combined as usize & 63] as char
        } else {
            '='
        });
    }
    encoded
}

#[cfg(test)]
#[path = "tests/compose.rs"]
mod tests;
