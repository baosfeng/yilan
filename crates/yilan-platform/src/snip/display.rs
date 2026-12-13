//! 屏幕列表与像素尺寸（macOS: CoreGraphics；其它平台空表降级）。

use super::geometry::SnipRect;

/// 一块屏幕的几何：点框 + 像素尺寸。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DisplayInfo {
    pub id: u32,
    /// 全局 CG 点框（左上原点）。
    pub frame: SnipRect,
    pub pixel_w: u32,
    pub pixel_h: u32,
}

impl DisplayInfo {
    /// 缩放比 = 像素宽 ÷ 点宽；点宽为 0 时按 1x 兜底。
    pub fn scale(&self) -> f64 {
        if self.frame.w > 0.0 && self.pixel_w > 0 {
            f64::from(self.pixel_w) / self.frame.w
        } else {
            1.0
        }
    }

    pub fn pixel_size(&self) -> (u32, u32) {
        (self.pixel_w, self.pixel_h)
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use std::ffi::c_void;

    use super::DisplayInfo;
    use crate::cf;
    use crate::snip::geometry::SnipRect;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct CGPoint {
        x: f64,
        y: f64,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct CGSize {
        w: f64,
        h: f64,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct CGRect {
        origin: CGPoint,
        size: CGSize,
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGGetActiveDisplayList(max_displays: u32, displays: *mut u32, count: *mut u32) -> i32;
        fn CGDisplayBounds(display: u32) -> CGRect;
        fn CGDisplayCopyDisplayMode(display: u32) -> *mut c_void;
        fn CGDisplayModeGetPixelWidth(mode: *mut c_void) -> usize;
        fn CGDisplayModeGetPixelHeight(mode: *mut c_void) -> usize;
        fn CGDisplayModeGetWidth(mode: *mut c_void) -> usize;
        fn CGDisplayModeGetHeight(mode: *mut c_void) -> usize;
        fn CGMainDisplayID() -> u32;
    }

    /// 一块屏的像素尺寸：优先 display mode 的像素宽高，取不到时按点尺寸兜底。
    fn pixel_size(display: u32) -> (u32, u32) {
        let mode = unsafe { CGDisplayCopyDisplayMode(display) };
        if mode.is_null() {
            return (0, 0);
        }
        let (mut w, mut h) = unsafe {
            (
                CGDisplayModeGetPixelWidth(mode),
                CGDisplayModeGetPixelHeight(mode),
            )
        };
        if w == 0 || h == 0 {
            w = unsafe { CGDisplayModeGetWidth(mode) };
            h = unsafe { CGDisplayModeGetHeight(mode) };
        }
        cf::release(mode.cast());
        (w as u32, h as u32)
    }

    pub fn list() -> Vec<DisplayInfo> {
        let mut ids = [0u32; 16];
        let mut count = 0u32;
        let status =
            unsafe { CGGetActiveDisplayList(ids.len() as u32, ids.as_mut_ptr(), &mut count) };
        if status != 0 {
            return Vec::new();
        }
        let count = (count as usize).min(ids.len());
        ids[..count]
            .iter()
            .map(|id| {
                let bounds = unsafe { CGDisplayBounds(*id) };
                let (pixel_w, pixel_h) = pixel_size(*id);
                DisplayInfo {
                    id: *id,
                    frame: SnipRect::new(
                        bounds.origin.x,
                        bounds.origin.y,
                        bounds.size.w,
                        bounds.size.h,
                    ),
                    pixel_w,
                    pixel_h,
                }
            })
            .collect()
    }

    pub fn primary_height() -> f64 {
        let bounds = unsafe { CGDisplayBounds(CGMainDisplayID()) };
        bounds.size.h
    }
}

/// 非 macOS：无屏幕几何可用，空表降级（业务层显示「—」）。
#[cfg(not(target_os = "macos"))]
mod imp {
    use super::DisplayInfo;

    pub fn list() -> Vec<DisplayInfo> {
        Vec::new()
    }

    pub fn primary_height() -> f64 {
        0.0
    }
}

/// 当前活动屏幕列表（macOS 按 CoreGraphics 顺序）。
pub fn list_displays() -> Vec<DisplayInfo> {
    imp::list()
}

/// 主屏高度（点）：AppKit 底左原点 ↔ CG 左上原点翻转用。
pub fn primary_display_height() -> f64 {
    imp::primary_height()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_derives_from_pixels_and_points() {
        let retina = DisplayInfo {
            id: 1,
            frame: SnipRect::new(0.0, 0.0, 1512.0, 982.0),
            pixel_w: 3024,
            pixel_h: 1964,
        };
        assert!((retina.scale() - 2.0).abs() < f64::EPSILON);
        let plain = DisplayInfo {
            id: 2,
            frame: SnipRect::new(-1280.0, 0.0, 1280.0, 800.0),
            pixel_w: 1280,
            pixel_h: 800,
        };
        assert!((plain.scale() - 1.0).abs() < f64::EPSILON);
        let broken = DisplayInfo {
            id: 3,
            frame: SnipRect::default(),
            pixel_w: 0,
            pixel_h: 0,
        };
        assert_eq!(broken.scale(), 1.0);
    }

    #[test]
    fn display_list_is_consistent() {
        // 真机：至少一块屏，像素不小于点、坐标可为负；无头环境允许空表。
        for display in list_displays() {
            assert!(display.frame.w > 0.0 && display.frame.h > 0.0);
            assert!(display.pixel_w > 0 && display.pixel_h > 0);
            assert!(display.scale() >= 1.0);
        }
        let _ = primary_display_height();
    }
}
