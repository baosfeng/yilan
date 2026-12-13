//! 窗口列表（macOS: CGWindowListCopyWindowInfo；未授权或非 macOS 返回空表）。

use super::geometry::SnipRect;
use super::permission;

/// 一条窗口记录；`frame` 为全局 CG 点坐标（左上原点）。
#[derive(Clone, Debug, PartialEq)]
pub struct WindowInfo {
    pub id: u32,
    pub pid: i32,
    pub layer: i32,
    pub owner: String,
    pub title: String,
    pub frame: SnipRect,
}

#[cfg(target_os = "macos")]
mod imp {
    use std::ffi::c_void;

    use super::WindowInfo;
    use crate::cf;
    use crate::snip::geometry::SnipRect;

    /// kCGWindowListOptionOnScreenOnly
    const ON_SCREEN_ONLY: u32 = 1;
    /// kCGWindowListExcludeDesktopElements
    const EXCLUDE_DESKTOP_ELEMENTS: u32 = 1 << 4;

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGWindowListCopyWindowInfo(option: u32, relative_to_window: u32) -> *const c_void;
    }

    fn number(dict: cf::CFDictionaryRef, key: &str) -> Option<i64> {
        cf::dict_get(dict, key).and_then(cf::number_i64)
    }

    fn text(dict: cf::CFDictionaryRef, key: &str) -> String {
        cf::dict_get(dict, key)
            .and_then(cf::string_value)
            .unwrap_or_default()
    }

    fn rect(dict: cf::CFDictionaryRef, key: &str) -> Option<SnipRect> {
        let bounds = cf::dict_get(dict, key)?;
        Some(SnipRect::new(
            cf::dict_get(bounds, "X").and_then(cf::number_f64)?,
            cf::dict_get(bounds, "Y").and_then(cf::number_f64)?,
            cf::dict_get(bounds, "Width").and_then(cf::number_f64)?,
            cf::dict_get(bounds, "Height").and_then(cf::number_f64)?,
        ))
    }

    pub fn list() -> Vec<WindowInfo> {
        if !super::permission::screen_recording_granted() {
            return Vec::new();
        }
        let array =
            unsafe { CGWindowListCopyWindowInfo(ON_SCREEN_ONLY | EXCLUDE_DESKTOP_ELEMENTS, 0) };
        if array.is_null() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for value in cf::array_values(array) {
            let (Some(id), Some(pid), Some(layer), Some(frame)) = (
                number(value, "kCGWindowNumber"),
                number(value, "kCGWindowOwnerPID"),
                number(value, "kCGWindowLayer"),
                rect(value, "kCGWindowBounds"),
            ) else {
                continue;
            };
            out.push(WindowInfo {
                id: id as u32,
                pid: pid as i32,
                layer: layer as i32,
                owner: text(value, "kCGWindowOwnerName"),
                title: text(value, "kCGWindowName"),
                frame,
            });
        }
        cf::release(array);
        out
    }
}

/// 非 macOS：窗口检测不实现，空表降级。
#[cfg(not(target_os = "macos"))]
mod imp {
    use super::WindowInfo;

    pub fn list() -> Vec<WindowInfo> {
        Vec::new()
    }
}

/// 当前屏幕上的窗口（前后序：数组第一个在最前）。
/// 未授予屏幕录制权限时返回空表，不崩、不空转。
pub fn list_windows() -> Vec<WindowInfo> {
    if !permission::screen_recording_granted() {
        return Vec::new();
    }
    imp::list()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_list_never_panics() {
        let windows = list_windows();
        // 未授权时为空表；已授权时有屏幕内容才有窗口，二者都不应 panic。
        for window in &windows {
            assert!(window.frame.w >= 0.0 && window.frame.h >= 0.0);
        }
        assert_eq!(windows.is_empty(), list_windows().is_empty());
    }
}
