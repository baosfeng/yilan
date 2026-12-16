//! 非 macOS 兜底：arboard 读写 + 无合成粘贴能力。
//!
//! 只要求编译通过与降级语义；未实机验证（验收里单列）。

use std::borrow::Cow;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::Mutex;

use arboard::Clipboard;

use super::{extension_for_uti, ClipboardContent, ClipboardPort, ClipboardRead, SourceApp};

pub struct FallbackClipboard {
    clipboard: Mutex<Option<Clipboard>>,
}

impl Default for FallbackClipboard {
    fn default() -> Self {
        Self {
            clipboard: Mutex::new(Clipboard::new().ok()),
        }
    }
}

impl FallbackClipboard {
    fn with_clipboard<T>(
        &self,
        action: impl FnOnce(&mut Clipboard) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut guard = self
            .clipboard
            .lock()
            .map_err(|_| "剪贴板不可用".to_string())?;
        if guard.is_none() {
            *guard = Clipboard::new().ok();
        }
        let clipboard = guard.as_mut().ok_or_else(|| "剪贴板不可用".to_string())?;
        action(clipboard)
    }
}

impl ClipboardPort for FallbackClipboard {
    fn change_count(&self) -> Option<i64> {
        // arboard 没有 changeCount：用内容签名近似，空内容返回 0。
        let mut hasher = DefaultHasher::new();
        self.read(&[]).ok()?.content?.hash(&mut hasher);
        Some(hasher.finish() as i64)
    }

    fn read(&self, _ignored_bundle_ids: &[String]) -> Result<ClipboardRead, String> {
        let text =
            self.with_clipboard(|clipboard| clipboard.get_text().map_err(|err| err.to_string()));
        if let Ok(text) = text {
            if !text.is_empty() {
                return Ok(ClipboardRead {
                    content: Some(ClipboardContent::Text {
                        text,
                        rtf: None,
                        html: None,
                    }),
                    hidden: false,
                    source: None,
                });
            }
        }
        let image =
            self.with_clipboard(|clipboard| clipboard.get_image().map_err(|err| err.to_string()));
        if let Ok(image) = image {
            let mut png = Vec::new();
            let buffer = image::RgbaImage::from_raw(
                image.width as u32,
                image.height as u32,
                image.bytes.into_owned(),
            )
            .ok_or_else(|| "图片字节长度不匹配".to_string())?;
            image::DynamicImage::ImageRgba8(buffer)
                .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
                .map_err(|err| err.to_string())?;
            return Ok(ClipboardRead {
                content: Some(ClipboardContent::Image {
                    bytes: png,
                    uti: "public.png".to_string(),
                }),
                hidden: false,
                source: None,
            });
        }
        Ok(ClipboardRead::default())
    }

    fn write_text(&self, text: &str) -> Result<(), String> {
        self.with_clipboard(|clipboard| clipboard.set_text(text).map_err(|err| err.to_string()))
    }

    fn write_image(&self, bytes: &[u8], _uti: &str) -> Result<(), String> {
        let decoded = image::load_from_memory(bytes).map_err(|err| err.to_string())?;
        let rgba = decoded.to_rgba8();
        let (width, height) = rgba.dimensions();
        self.with_clipboard(|clipboard| {
            clipboard
                .set_image(arboard::ImageData {
                    width: width as usize,
                    height: height as usize,
                    bytes: Cow::Owned(rgba.into_raw()),
                })
                .map_err(|err| err.to_string())
        })
    }

    fn write_files(&self, paths: &[PathBuf]) -> Result<(), String> {
        // 无法写多文件时退化为纯文本路径。
        let text = paths
            .iter()
            .map(|path| path.to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("\n");
        self.write_text(&text)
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

/// UTI → 扩展名（写回时使用）。
pub fn fallback_extension(uti: &str) -> &'static str {
    extension_for_uti(uti)
}
