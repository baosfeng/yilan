//! 贴图内容命令的纯逻辑（无 AppKit）：文本规范化 / 颜色解析 / 文件原图 vs 图标策略 / PNG 编码。

use std::path::Path;

use yilan_core::snip::pin_content::{
    file_pin_shows_original, normalize_hex_color, normalize_pin_text, PinContent,
};
use yilan_core::snip::pin_image::RgbaBuffer;

/// 文件贴图的落点：原图位图，或系统文件图标位图。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilePinMode {
    Original,
    Icon,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilePinPlan {
    pub path: String,
    pub mode: FilePinMode,
}

/// 文本贴图入参规范化；返回（绘图文本，持久化内容类型）。
pub fn plan_text(raw: &str) -> Result<(String, PinContent), String> {
    let text = normalize_pin_text(raw)?;
    let content = PinContent::Text { text: text.clone() };
    Ok((text, content))
}

/// 颜色贴图入参校验；返回（规范 `#rrggbb`，持久化内容类型）。
pub fn plan_color(raw: &str) -> Result<(String, PinContent), String> {
    let hex = normalize_hex_color(raw).ok_or_else(|| format!("无效的颜色值：{}", raw.trim()))?;
    let content = PinContent::Color { hex: hex.clone() };
    Ok((hex, content))
}

/// 文件贴图计划：路径去空白 → 必须存在；再由 `snip.pinDisplayImageFiles` + 扩展名决定原图 / 图标。
pub fn plan_file(
    raw: &str,
    display_image_files: bool,
    exists: impl FnOnce(&Path) -> bool,
) -> Result<FilePinPlan, String> {
    let path = raw.trim();
    if path.is_empty() {
        return Err("缺少文件路径".to_string());
    }
    if !exists(Path::new(path)) {
        return Err(format!("文件不存在：{path}"));
    }
    let mode = if file_pin_shows_original(display_image_files, path) {
        FilePinMode::Original
    } else {
        FilePinMode::Icon
    };
    Ok(FilePinPlan {
        path: path.to_string(),
        mode,
    })
}

/// RGBA 位图 → PNG 字节（与 pin_store::encode_png 同口径；跨平台可用）。
pub fn encode_png(buffer: &RgbaBuffer) -> Result<Vec<u8>, String> {
    let rgba = image::RgbaImage::from_raw(buffer.width, buffer.height, buffer.pixels.clone())
        .ok_or_else(|| "贴图位图尺寸不匹配".to_string())?;
    let mut png = Vec::new();
    image::DynamicImage::ImageRgba8(rgba)
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .map_err(|error| format!("编码贴图失败：{error}"))?;
    Ok(png)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_plan_normalizes_and_rejects_blank() {
        let (text, content) = plan_text(" 你好\r\n世界  ").expect("文本");
        assert_eq!(text, " 你好\n世界");
        assert_eq!(content, PinContent::Text { text: text.clone() });
        assert_eq!(plan_text("  \n").unwrap_err(), "文本为空");
        assert!(plan_text(&"字".repeat(4001)).is_err());
    }

    #[test]
    fn color_plan_normalizes_and_rejects_invalid() {
        let (hex, content) = plan_color(" #ABC ").expect("颜色");
        assert_eq!(hex, "#aabbcc");
        assert_eq!(
            content,
            PinContent::Color {
                hex: "#aabbcc".into()
            }
        );
        assert!(plan_color("#12").unwrap_err().contains("无效的颜色值"));
        assert!(plan_color("red").is_err());
    }

    #[test]
    fn file_plan_uses_setting_and_extension() {
        let png = "/tmp/yilan-pin-test.png";
        let plan = plan_file(" /tmp/yilan-pin-test.png ", true, |path| {
            path == Path::new(png)
        })
        .unwrap();
        assert_eq!(plan.path, png);
        assert_eq!(plan.mode, FilePinMode::Original);
        // 开关关闭 → 图片文件也贴图标
        assert_eq!(
            plan_file(png, false, |_| true).unwrap().mode,
            FilePinMode::Icon
        );
        // 非图片文件始终贴图标
        assert_eq!(
            plan_file("/tmp/a.pdf", true, |_| true).unwrap().mode,
            FilePinMode::Icon
        );
        // 空路径 / 不存在
        assert_eq!(plan_file("  ", true, |_| true).unwrap_err(), "缺少文件路径");
        assert!(plan_file("/tmp/none", true, |_| false)
            .unwrap_err()
            .contains("文件不存在"));
    }

    #[test]
    fn encodes_rgba_to_png() {
        let buffer = RgbaBuffer::new(1, 1, vec![255, 0, 0, 255]);
        let png = encode_png(&buffer).expect("PNG");
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    }
}
