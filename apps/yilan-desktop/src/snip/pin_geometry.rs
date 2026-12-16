//! 贴图窗的几何 / 编码 / 时间小工具：CG↔AppKit 翻转、PNG→NSImage、滚轮步进。

use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use objc2::rc::Retained;
use objc2::AnyThread;
use objc2_app_kit::{NSEvent, NSImage};
use objc2_foundation::{NSData, NSPoint, NSRect, NSSize};

use yilan_core::snip::pin_image::RgbaBuffer;
use yilan_core::snip::Rect;

pub(crate) fn ns_image(buffer: &RgbaBuffer) -> Result<Retained<NSImage>, String> {
    let rgba = image::RgbaImage::from_raw(buffer.width, buffer.height, buffer.pixels.clone())
        .ok_or_else(|| "贴图位图尺寸不匹配".to_string())?;
    let mut png = Vec::new();
    image::DynamicImage::ImageRgba8(rgba)
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .map_err(|error| format!("编码贴图失败：{error}"))?;
    let data = NSData::with_bytes(&png);
    NSImage::initWithData(NSImage::alloc(), &data).ok_or_else(|| "NSImage 初始化失败".to_string())
}

pub(crate) fn scroll_steps(event: &NSEvent) -> f64 {
    let delta = event.scrollingDeltaY();
    let steps = if event.hasPreciseScrollingDeltas() {
        delta / 10.0
    } else {
        delta
    };
    if steps.is_finite() {
        steps.clamp(-10.0, 10.0)
    } else {
        0.0
    }
}

pub(crate) fn default_origin(width: f64, height: f64) -> (f64, f64) {
    let mouse = NSEvent::mouseLocation();
    let cg_y = primary_height() - mouse.y - height / 2.0;
    (mouse.x - width / 2.0, cg_y)
}

pub(crate) fn screen_scale() -> f64 {
    yilan_platform::snip::list_displays()
        .first()
        .map(|display| display.scale())
        .filter(|scale| scale.is_finite() && *scale > 0.0)
        .unwrap_or(1.0)
}

fn primary_height() -> f64 {
    yilan_platform::snip::primary_display_height()
}

pub(crate) fn content_rect(size: NSSize) -> NSRect {
    NSRect {
        origin: NSPoint { x: 0.0, y: 0.0 },
        size,
    }
}

pub(crate) fn cg_to_appkit(frame: Rect) -> NSRect {
    NSRect {
        origin: NSPoint {
            x: frame.x,
            y: primary_height() - frame.y - frame.h,
        },
        size: NSSize {
            width: frame.w,
            height: frame.h,
        },
    }
}

pub(crate) fn appkit_to_cg(frame: NSRect) -> Rect {
    Rect::new(
        frame.origin.x,
        primary_height() - frame.origin.y - frame.size.height,
        frame.size.width,
        frame.size.height,
    )
}

static SERIAL: Mutex<u64> = Mutex::new(0);

pub(crate) fn next_id() -> u64 {
    SERIAL
        .lock()
        .map(|mut value| {
            *value += 1;
            *value
        })
        .unwrap_or(1)
}

/// 从清单恢复旧 id 后占住号段，避免新贴图与已恢复贴图撞号。
pub(crate) fn reserve_ids(max_id: u64) {
    if let Ok(mut value) = SERIAL.lock() {
        if *value < max_id {
            *value = max_id;
        }
    }
}

pub(crate) fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or_default()
}
