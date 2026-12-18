//! 贴图内容类型与纯逻辑：文本规范、颜色解析 / 色块、图片文件判定。
//!
//! 只做数据与像素；平台渲染（AppKit 文本 / 文件图标）在 `yilan-platform::snip::pin_render`。

use serde::{Deserialize, Serialize};

use crate::snip::pin_image::RgbaBuffer;

/// 文本贴图最大字数（Unicode scalar）；超过返回错误，避免生成巨型位图。
pub const PIN_TEXT_MAX_CHARS: usize = 4_000;
/// 颜色贴图默认边长（像素；按屏 backing scale 折算显示点数）。
pub const PIN_COLOR_SWATCH_PX: u32 = 128;
/// 色块可见性边框（深 / 浅背景上都可见）。
pub const PIN_COLOR_BORDER_PX: u32 = 2;
pub const PIN_COLOR_BORDER_RGBA: [u8; 4] = [128, 128, 128, 255];

/// 一张贴图的内容来源；渲染后统一存位图，类型只作元信息（持久化 / 贴图管理展示）。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PinContent {
    #[default]
    Image,
    Text {
        text: String,
    },
    File {
        path: String,
    },
    Color {
        hex: String,
    },
}

impl PinContent {
    /// 旧版默认类型（截图 / 剪贴板图片 / 选区贴图）。
    pub fn is_image(&self) -> bool {
        matches!(self, Self::Image)
    }

    /// JSON `kind` 字面量 / UI 标签键。
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Image => "image",
            Self::Text { .. } => "text",
            Self::File { .. } => "file",
            Self::Color { .. } => "color",
        }
    }
}

/// 文本规范化：统一换行、去尾部空白；空 / 全空白 / 超长报错。保留前导缩进。
pub fn normalize_pin_text(raw: &str) -> Result<String, String> {
    let unified = raw.replace("\r\n", "\n").replace('\r', "\n");
    let text = unified.trim_end();
    if text.trim().is_empty() {
        return Err("文本为空".to_string());
    }
    if text.chars().count() > PIN_TEXT_MAX_CHARS {
        return Err(format!("文本过长（最多 {PIN_TEXT_MAX_CHARS} 字）"));
    }
    Ok(text.to_string())
}

/// 按扩展名白名单判断图片文件（不读文件内容）。
pub fn is_image_file_path(path: &str) -> bool {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    let Some((_, extension)) = name.rsplit_once('.') else {
        return false;
    };
    matches!(
        extension.to_ascii_lowercase().as_str(),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "tif" | "tiff" | "heic" | "heif" | "ico"
    )
}

/// `snip.pinDisplayImageFiles=true` 且是图片文件 → 贴原图；否则贴文件图标。
pub fn file_pin_shows_original(display_image_files: bool, path: &str) -> bool {
    display_image_files && is_image_file_path(path)
}

/// 解析 `#RGB` / `#RRGGBB`（大小写均可、两侧空白忽略）；其它格式返回 None。
pub fn parse_hex_color(text: &str) -> Option<[u8; 3]> {
    let hex = text.trim().strip_prefix('#')?;
    let parse_pair = |pair: &str| u8::from_str_radix(pair, 16).ok();
    match hex.len() {
        3 => {
            let mut digits = [0u8; 3];
            for (index, ch) in hex.chars().enumerate() {
                if !ch.is_ascii_hexdigit() {
                    return None;
                }
                let value = ch.to_digit(16)? as u8;
                digits[index] = value * 17;
            }
            Some(digits)
        }
        6 => {
            if !hex.is_ascii() {
                return None;
            }
            Some([
                parse_pair(&hex[0..2])?,
                parse_pair(&hex[2..4])?,
                parse_pair(&hex[4..6])?,
            ])
        }
        _ => None,
    }
}

/// 规范化为小写 `#rrggbb`；非法返回 None。
pub fn normalize_hex_color(text: &str) -> Option<String> {
    parse_hex_color(text).map(|[r, g, b]| format!("#{r:02x}{g:02x}{b:02x}"))
}

/// 纯色色块位图：`size` 夹到 8..=512，最外 `PIN_COLOR_BORDER_PX` 像素为灰色边框。
pub fn color_swatch(hex: &str, size: u32) -> Option<RgbaBuffer> {
    let [r, g, b] = parse_hex_color(hex)?;
    let size = size.clamp(8, 512);
    let border = PIN_COLOR_BORDER_PX.min(size / 2);
    let mut pixels = vec![0u8; (size as usize) * (size as usize) * 4];
    for y in 0..size {
        for x in 0..size {
            let edge = x < border || y < border || x >= size - border || y >= size - border;
            let pixel = if edge {
                PIN_COLOR_BORDER_RGBA
            } else {
                [r, g, b, 255]
            };
            let index = ((y as usize) * (size as usize) + (x as usize)) * 4;
            pixels[index..index + 4].copy_from_slice(&pixel);
        }
    }
    Some(RgbaBuffer::new(size, size, pixels))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(buffer: &RgbaBuffer, x: u32, y: u32) -> [u8; 4] {
        let index = ((y as usize) * (buffer.width as usize) + (x as usize)) * 4;
        [
            buffer.pixels[index],
            buffer.pixels[index + 1],
            buffer.pixels[index + 2],
            buffer.pixels[index + 3],
        ]
    }

    #[test]
    fn content_serializes_variants_and_defaults_old_records_to_image() {
        assert_eq!(PinContent::default(), PinContent::Image);
        assert_eq!(
            serde_json::to_string(&PinContent::Image).unwrap(),
            r#"{"kind":"image"}"#
        );
        assert_eq!(
            serde_json::to_string(&PinContent::Text {
                text: "你好".into()
            })
            .unwrap(),
            r#"{"kind":"text","text":"你好"}"#
        );
        assert_eq!(
            serde_json::to_string(&PinContent::File {
                path: "/tmp/a.png".into()
            })
            .unwrap(),
            r#"{"kind":"file","path":"/tmp/a.png"}"#
        );
        assert_eq!(
            serde_json::to_string(&PinContent::Color {
                hex: "#ff0000".into()
            })
            .unwrap(),
            r##"{"kind":"color","hex":"#ff0000"}"##
        );
        let legacy: PinContent = serde_json::from_str("null").unwrap_or_default();
        assert_eq!(legacy, PinContent::Image);
        assert_eq!(
            serde_json::from_str::<PinContent>(r#"{"kind":"text","text":"x"}"#).unwrap(),
            PinContent::Text { text: "x".into() }
        );
    }

    #[test]
    fn text_is_normalized_and_rejects_empty_or_oversized() {
        assert_eq!(normalize_pin_text("  a\r\n b  \n").unwrap(), "  a\n b");
        assert_eq!(normalize_pin_text("\r").unwrap_err(), "文本为空");
        assert!(normalize_pin_text("   \n\t").is_err());
        let max = "字".repeat(PIN_TEXT_MAX_CHARS);
        assert_eq!(
            normalize_pin_text(&max).unwrap().chars().count(),
            PIN_TEXT_MAX_CHARS
        );
        let over = "字".repeat(PIN_TEXT_MAX_CHARS + 1);
        assert!(normalize_pin_text(&over).unwrap_err().contains("过长"));
    }

    #[test]
    fn parses_hex_colors_and_normalizes() {
        assert_eq!(parse_hex_color("#ff0000"), Some([255, 0, 0]));
        assert_eq!(parse_hex_color("  #0F8 "), Some([0, 255, 136]));
        assert_eq!(normalize_hex_color("#ABC").as_deref(), Some("#aabbcc"));
        assert_eq!(parse_hex_color("#12345"), None);
        assert_eq!(parse_hex_color("ff0000"), None);
        assert_eq!(parse_hex_color("#gggggg"), None);
        assert_eq!(parse_hex_color("rgb(1,2,3)"), None);
    }

    #[test]
    fn color_swatch_fills_center_and_keeps_border() {
        let swatch = color_swatch("#12ab34", 16).unwrap();
        assert_eq!((swatch.width, swatch.height), (16, 16));
        assert_eq!(swatch.pixels.len(), 16 * 16 * 4);
        assert_eq!(pixel(&swatch, 0, 0), PIN_COLOR_BORDER_RGBA);
        assert_eq!(pixel(&swatch, 8, 8), [0x12, 0xab, 0x34, 255]);
        assert!(color_swatch("nope", 16).is_none());
        // size 夹到 8..=512
        assert_eq!(color_swatch("#000", 1).unwrap().width, 8);
        assert_eq!(color_swatch("#000", 9999).unwrap().width, 512);
    }

    #[test]
    fn image_extension_and_display_flag_pick_original_vs_icon() {
        assert!(is_image_file_path("/tmp/a.PNG"));
        assert!(is_image_file_path("/tmp/a.jpeg"));
        assert!(is_image_file_path("/tmp/a.heic"));
        assert!(!is_image_file_path("/tmp/a.txt"));
        assert!(!is_image_file_path("/tmp/dir.with.dot/noext"));
        assert!(!is_image_file_path(""));
        assert!(file_pin_shows_original(true, "/tmp/a.png"));
        assert!(!file_pin_shows_original(false, "/tmp/a.png"));
        assert!(!file_pin_shows_original(true, "/tmp/a.pdf"));
    }
}
