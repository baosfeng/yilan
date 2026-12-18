//! 非 macOS 占位：贴图窗仅支持 macOS（上层拿到清晰错误）。

use yilan_core::snip::pin_image::RgbaBuffer;

pub fn prefers_dark() -> bool {
    false
}

pub fn render_text(_text: &str, _dark: bool) -> Result<RgbaBuffer, String> {
    Err("贴图窗仅支持 macOS".to_string())
}

pub fn render_file_icon(_path: &str) -> Result<RgbaBuffer, String> {
    Err("贴图窗仅支持 macOS".to_string())
}
