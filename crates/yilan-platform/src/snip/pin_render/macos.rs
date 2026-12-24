//! macOS 贴图内容渲染：文字（NSAttributedString 系统字体）与文件图标（NSWorkspace）。
//!
//! 离屏 NSBitmapImageRep + NSGraphicsContext 绘制，可在工作线程调用；像素按主屏
//! backing scale 放大，贴图窗按像素 / scale 折算点数 → Retina 清晰且显示尺寸不随屏变。

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::AnyThread;
use objc2_app_kit::{
    NSAttributedStringNSExtendedStringDrawing, NSBitmapImageRep, NSColor, NSDeviceRGBColorSpace,
    NSFont, NSFontAttributeName, NSForegroundColorAttributeName, NSGraphicsContext,
    NSLineBreakMode, NSMutableParagraphStyle, NSParagraphStyleAttributeName, NSRectFill,
    NSStringDrawingOptions, NSWorkspace,
};
use objc2_foundation::{
    NSAttributedString, NSAttributedStringKey, NSDictionary, NSPoint, NSRect, NSSize, NSString,
    NSUserDefaults,
};

use yilan_core::snip::pin_image::RgbaBuffer;

const TEXT_FONT_PT: f64 = 15.0;
const TEXT_PADDING_PT: f64 = 12.0;
const TEXT_MAX_WIDTH_PT: f64 = 360.0;
const TEXT_LINE_SPACING_PT: f64 = 3.0;
const TEXT_MAX_PIXELS: u64 = 6_000_000;
const ICON_PT: f64 = 128.0;

fn screen_scale() -> f64 {
    let scale = crate::snip::list_displays()
        .first()
        .map(|display| display.scale())
        .unwrap_or(1.0);
    if scale.is_finite() {
        scale.clamp(1.0, 3.0)
    } else {
        1.0
    }
}

/// 系统当前是否深色外观（读 `AppleInterfaceStyle`；无值 = 浅色）。
pub fn prefers_dark() -> bool {
    let defaults = NSUserDefaults::standardUserDefaults();
    defaults
        .stringForKey(&NSString::from_str("AppleInterfaceStyle"))
        .map(|style| style.to_string().eq_ignore_ascii_case("dark"))
        .unwrap_or(false)
}

fn make_bitmap(width: usize, height: usize) -> Result<Retained<NSBitmapImageRep>, String> {
    // SAFETY: planes=null 让 AppKit 自分配缓冲；宽高来自已校验的像素数。
    let rep = unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(),
            std::ptr::null_mut(),
            width as isize,
            height as isize,
            8,
            4,
            true,
            false,
            NSDeviceRGBColorSpace,
            0,
            0,
        )
    };
    rep.ok_or_else(|| "创建贴图位图失败".to_string())
}

/// NSBitmapImageRep（RGBA 预乘）→ 直通 RGBA 缓冲。
fn read_bitmap(rep: &NSBitmapImageRep, width: u32, height: u32) -> RgbaBuffer {
    let row_bytes = rep.bytesPerRow().max(0) as usize;
    let tight = width as usize * 4;
    let data = rep.bitmapData();
    let mut pixels = vec![0u8; tight * height as usize];
    if !data.is_null() && row_bytes >= tight {
        let source = unsafe { std::slice::from_raw_parts(data, row_bytes * height as usize) };
        for row in 0..height as usize {
            let from = row * row_bytes;
            pixels[row * tight..(row + 1) * tight].copy_from_slice(&source[from..from + tight]);
        }
        if rep.samplesPerPixel() == 4 && rep.hasAlpha() && !rep.isPlanar() {
            for pixel in pixels.as_chunks_mut::<4>().0 {
                let alpha = u32::from(pixel[3]);
                if alpha == 0 {
                    pixel[0] = 0;
                    pixel[1] = 0;
                    pixel[2] = 0;
                } else if alpha < 255 {
                    for channel in &mut pixel[..3] {
                        *channel = ((u32::from(*channel) * 255 + alpha / 2) / alpha).min(255) as u8;
                    }
                }
            }
        }
    }
    RgbaBuffer::new(width, height, pixels)
}

/// 文字贴图：系统字体 15pt、行距 3pt、按字符换行、最大宽 360pt、内边距 12pt。
/// 浅色：白底 `#1F2328` 字；深色：`#1E1E1E` 底 `#F2F2F2` 字。
pub fn render_text(text: &str, dark: bool) -> Result<RgbaBuffer, String> {
    let text = text.trim_end();
    if text.trim().is_empty() {
        return Err("文本为空".to_string());
    }
    let scale = screen_scale();
    let padding = TEXT_PADDING_PT * scale;
    let max_text_width = (TEXT_MAX_WIDTH_PT * scale).max(1.0);
    let font = NSFont::systemFontOfSize(TEXT_FONT_PT * scale);
    let foreground = if dark {
        (0.95_f64, 0.95_f64, 0.95_f64)
    } else {
        (0.122_f64, 0.137_f64, 0.157_f64)
    };
    let background = if dark {
        (0.118_f64, 0.118_f64, 0.118_f64)
    } else {
        (1.0_f64, 1.0_f64, 1.0_f64)
    };
    let text_color =
        NSColor::colorWithSRGBRed_green_blue_alpha(foreground.0, foreground.1, foreground.2, 1.0);
    let paragraph = NSMutableParagraphStyle::new();
    paragraph.setLineSpacing(TEXT_LINE_SPACING_PT * scale);
    paragraph.setLineBreakMode(NSLineBreakMode::ByCharWrapping);
    // SAFETY: 属性名是 AppKit 提供的常量 extern static，只读使用。
    let attributes: Retained<NSDictionary<NSAttributedStringKey, AnyObject>> = unsafe {
        NSDictionary::from_slices(
            &[
                NSFontAttributeName,
                NSForegroundColorAttributeName,
                NSParagraphStyleAttributeName,
            ],
            &[
                &font as &AnyObject,
                &text_color as &AnyObject,
                &paragraph as &AnyObject,
            ],
        )
    };
    let string = NSString::from_str(text);
    // SAFETY: attributes 的值类型与 NSAttributedStringKey 约定一致。
    let attributed = unsafe {
        NSAttributedString::initWithString_attributes(
            NSAttributedString::alloc(),
            &string,
            Some(&attributes),
        )
    };
    let options =
        NSStringDrawingOptions::UsesLineFragmentOrigin | NSStringDrawingOptions::UsesFontLeading;
    let bounds = attributed.boundingRectWithSize_options_context(
        NSSize {
            width: max_text_width,
            height: 1_000_000.0,
        },
        options,
        None,
    );
    let text_width = bounds.size.width.ceil().max(1.0);
    let text_height = bounds.size.height.ceil().max(1.0);
    let width = (text_width + padding * 2.0).ceil();
    let height = (text_height + padding * 2.0).ceil();
    if width <= 0.0 || height <= 0.0 {
        return Err("文本贴图尺寸为 0".to_string());
    }
    if width * height > TEXT_MAX_PIXELS as f64 {
        return Err("文本贴图过大（超过 600 万像素）；请缩短文本".to_string());
    }
    let width = width as usize;
    let height = height as usize;
    let width_u32 = u32::try_from(width).map_err(|_| "文本贴图过宽".to_string())?;
    let height_u32 = u32::try_from(height).map_err(|_| "文本贴图过高".to_string())?;
    let rep = make_bitmap(width, height)?;
    let context = NSGraphicsContext::graphicsContextWithBitmapImageRep(&rep)
        .ok_or_else(|| "创建文字绘制上下文失败".to_string())?;
    NSGraphicsContext::saveGraphicsState_class();
    NSGraphicsContext::setCurrentContext(Some(&context));
    NSColor::colorWithSRGBRed_green_blue_alpha(background.0, background.1, background.2, 1.0)
        .setFill();
    NSRectFill(NSRect {
        origin: NSPoint { x: 0.0, y: 0.0 },
        size: NSSize {
            width: width as f64,
            height: height as f64,
        },
    });
    attributed.drawWithRect_options_context(
        NSRect {
            origin: NSPoint {
                x: padding,
                y: padding,
            },
            size: NSSize {
                width: text_width,
                height: text_height,
            },
        },
        options,
        None,
    );
    NSGraphicsContext::restoreGraphicsState_class();
    Ok(read_bitmap(&rep, width_u32, height_u32))
}

/// 文件图标：NSWorkspace 系统图标，128pt（按主屏 scale 输出像素）。
pub fn render_file_icon(path: &str) -> Result<RgbaBuffer, String> {
    if !std::path::Path::new(path).is_file() {
        return Err(format!("文件不存在：{path}"));
    }
    let scale = screen_scale();
    let size = (ICON_PT * scale).round().max(8.0) as usize;
    let size_u32 = size as u32;
    let rep = make_bitmap(size, size)?;
    let workspace = NSWorkspace::sharedWorkspace();
    let image = workspace.iconForFile(&NSString::from_str(path));
    image.setSize(NSSize {
        width: ICON_PT,
        height: ICON_PT,
    });
    let context = NSGraphicsContext::graphicsContextWithBitmapImageRep(&rep)
        .ok_or_else(|| "创建文件图标绘制上下文失败".to_string())?;
    NSGraphicsContext::saveGraphicsState_class();
    NSGraphicsContext::setCurrentContext(Some(&context));
    image.drawInRect(NSRect {
        origin: NSPoint { x: 0.0, y: 0.0 },
        size: NSSize {
            width: size as f64,
            height: size as f64,
        },
    });
    NSGraphicsContext::restoreGraphicsState_class();
    Ok(read_bitmap(&rep, size_u32, size_u32))
}
