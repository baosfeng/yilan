//! 贴图窗动作：变换 / 重置 / 锚点缩放 / 透明度步进（只改数字与窗口，不碰全局状态）。

use objc2_foundation::{NSPoint, NSRect, NSSize};

use yilan_core::snip::pin::{adjust_alpha, alpha_locked, clamp_pin_scale, scroll_scale};
use yilan_core::snip::pin_image::{zoom_around, PinTransform};
use yilan_core::snip::{Point, Rect};

use super::pin_geometry::{content_rect, now_ms, ns_image, screen_scale};
use super::pin_window::{sync_geometry, with_entry, PinEntry};

pub(crate) fn transform(entry: &mut PinEntry, transform: PinTransform) {
    // 以当前位图为基准累积（M11.6 起与 pin_image 文档口径一致：连按 1 两次 = 180°，
    // 镜像为对合，灰度幂等，反色对合），持久化的 current PNG 就是最终画面。
    let mut next = entry.current.clone();
    next.apply(transform);
    let Ok(image) = ns_image(&next) else {
        return;
    };
    let ratio = if entry.current.width > 0 {
        entry.frame.size.width / f64::from(entry.current.width)
    } else {
        screen_scale().recip()
    };
    let width = f64::from(next.width) * ratio;
    let height = f64::from(next.height) * ratio;
    // 保持左上角不动（旋转后视觉中心稳定）
    let frame = NSRect {
        origin: NSPoint {
            x: entry.frame.origin.x,
            y: entry.frame.origin.y + entry.frame.size.height - height,
        },
        size: NSSize { width, height },
    };
    resize(entry, frame);
    entry.view.setImage(Some(&image));
    entry.current = next;
    match transform {
        PinTransform::RotateCw => entry.rotated = (entry.rotated + 1) % 4,
        PinTransform::RotateCcw => entry.rotated = (entry.rotated + 3) % 4,
        _ => {}
    }
    super::pin_window::save_entry_image(entry);
    sync_geometry(entry);
}

pub(crate) fn reset(entry: &mut PinEntry) {
    entry.alpha = 1.0;
    entry.panel.setAlphaValue(1.0);
    let ratio = screen_scale().recip();
    // 用当前画面尺寸（可能已旋转 90°）算 100% 尺寸；重置不清除非几何变换。
    let width = f64::from(entry.current.width) * ratio;
    let height = f64::from(entry.current.height) * ratio;
    let frame = NSRect {
        origin: entry.frame.origin,
        size: NSSize { width, height },
    };
    resize(entry, frame);
    entry.scale = 1.0;
    sync_geometry(entry);
}

fn resize(entry: &mut PinEntry, frame: NSRect) {
    entry.panel.setFrame_display(frame, true);
    entry.frame = frame;
    entry.view.setFrame(content_rect(frame.size));
}

pub(crate) fn zoom_center(entry: &mut PinEntry, ratio: f64) {
    let anchor = Point::new(
        entry.frame.origin.x + entry.frame.size.width / 2.0,
        entry.frame.origin.y + entry.frame.size.height / 2.0,
    );
    zoom(entry, anchor, ratio);
}

pub(crate) fn zoom_at(id: u64, local: Point, steps: f64) {
    with_entry(id, |entry| {
        let target = scroll_scale(entry.scale, steps);
        if (target - entry.scale).abs() < 1e-12 {
            return;
        }
        let ratio = target / entry.scale;
        let anchor = Point::new(
            entry.frame.origin.x + local.x,
            entry.frame.origin.y + local.y,
        );
        zoom(entry, anchor, ratio);
    });
}

pub(crate) fn zoom(entry: &mut PinEntry, anchor: Point, ratio: f64) {
    let frame = Rect::new(
        entry.frame.origin.x,
        entry.frame.origin.y,
        entry.frame.size.width,
        entry.frame.size.height,
    );
    let next = zoom_around(frame, anchor, ratio);
    let frame = NSRect {
        origin: NSPoint {
            x: next.x,
            y: next.y,
        },
        size: NSSize {
            width: next.w,
            height: next.h,
        },
    };
    resize(entry, frame);
    entry.scale = clamp_pin_scale(entry.scale * ratio);
    sync_geometry(entry);
}

pub(crate) fn adjust_alpha_for(id: u64, steps: f64) {
    with_entry(id, |entry| {
        // 拖动中与移动后冷却期内禁止改透明度（机械滚轮抖动防护）。
        if alpha_locked(entry.dragging, entry.last_drag_ms, now_ms()) {
            return;
        }
        entry.alpha = adjust_alpha(entry.alpha, steps);
        entry.panel.setAlphaValue(entry.alpha);
        sync_geometry(entry);
    });
}
