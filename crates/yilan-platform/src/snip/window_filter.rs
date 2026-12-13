//! 窗口命中的纯判定：层级白名单、最小边长、自家覆盖层排除、Dock 贴边带。
//!
//! 口径来自 M6 契约 §1.4：按 CGWindowList 前后序取第一个包含该点者，
//! 不按面积最小；Dock 整屏容器只在 96pt 贴边带内命中，且贴边带内不返回窗口。

use super::geometry::SnipRect;
use super::window_list::WindowInfo;

/// 普通窗口最小边长（pt）；系统层级豁免。
pub const MIN_WINDOW_SIDE: f64 = 20.0;
/// Dock 贴边带宽度（pt）。
pub const DOCK_EDGE_BAND: f64 = 96.0;
/// 收的层级：0 普通 / 20 Dock / 24 菜单栏 / 25 状态栏项。
pub const ALLOWED_LAYERS: [i32; 4] = [0, 20, 24, 25];
/// 自家进程的覆盖层从这一层起排除。
pub const OWN_OVERLAY_LAYER: i32 = 1000;
/// Dock 所在层级。
pub const DOCK_LAYER: i32 = 20;

/// 一次窗口命中的结果：命中窗口 + 最终选区（Dock 为贴边带）。
#[derive(Clone, Debug, PartialEq)]
pub struct WindowSelection {
    pub window: WindowInfo,
    pub rect: SnipRect,
    pub dock_band: bool,
}

/// 层级白名单：显式列举，其余一律不收。
pub fn layer_allowed(layer: i32) -> bool {
    ALLOWED_LAYERS.contains(&layer)
}

/// 系统层级（Dock / 菜单栏 / 状态栏项）豁免最小边长。
pub fn is_system_layer(layer: i32) -> bool {
    layer != 0 && layer_allowed(layer)
}

/// 窗口是否可参与命中。自家进程只排除 `layer >= 1000`（详情页等普通窗口仍要能选）。
pub fn candidate_ok(window: &WindowInfo, own_pid: Option<i32>) -> bool {
    if own_pid == Some(window.pid) && window.layer >= OWN_OVERLAY_LAYER {
        return false;
    }
    if !layer_allowed(window.layer) {
        return false;
    }
    if is_system_layer(window.layer) {
        return true;
    }
    window.frame.w >= MIN_WINDOW_SIDE && window.frame.h >= MIN_WINDOW_SIDE
}

/// 整屏 Dock 容器：层级 20 且盖住整块屏。
pub fn is_dock(window: &WindowInfo, display: &SnipRect) -> bool {
    if window.layer != DOCK_LAYER {
        return false;
    }
    window.frame.x <= display.x + 1.0
        && window.frame.y <= display.y + 1.0
        && window.frame.right() >= display.right() - 1.0
        && window.frame.bottom() >= display.bottom() - 1.0
}

/// 点所在最近的屏边贴边带；不在任何带内返回 None。
pub fn dock_band(display: &SnipRect, point: (f64, f64), band: f64) -> Option<SnipRect> {
    let (x, y) = point;
    if !display.contains(x, y) {
        return None;
    }
    let left = x - display.x;
    let right = display.right() - x;
    let top = y - display.y;
    let bottom = display.bottom() - y;
    let band_w = band.min(display.w);
    let band_h = band.min(display.h);
    let (distance, rect) = [
        (left, SnipRect::new(display.x, display.y, band_w, display.h)),
        (
            right,
            SnipRect::new(display.right() - band_w, display.y, band_w, display.h),
        ),
        (top, SnipRect::new(display.x, display.y, display.w, band_h)),
        (
            bottom,
            SnipRect::new(display.x, display.bottom() - band_h, display.w, band_h),
        ),
    ]
    .into_iter()
    .min_by(|a, b| a.0.total_cmp(&b.0))?;
    (distance <= band).then_some(rect)
}

/// 命中判定：Dock 贴边带优先，其余按前后序取第一个包含该点者。
pub fn hit_test(
    windows: &[WindowInfo],
    point: (f64, f64),
    display: &SnipRect,
    own_pid: Option<i32>,
) -> Option<WindowSelection> {
    if let Some(dock) = windows.iter().find(|window| is_dock(window, display)) {
        if let Some(rect) = dock_band(display, point, DOCK_EDGE_BAND) {
            return Some(WindowSelection {
                window: dock.clone(),
                rect,
                dock_band: true,
            });
        }
    }
    windows
        .iter()
        .filter(|window| candidate_ok(window, own_pid))
        // 整屏 Dock 容器只在贴边带内命中，带外不能当成普通窗口再命中一次。
        .filter(|window| !is_dock(window, display))
        .find(|window| window.frame.contains(point.0, point.1))
        .map(|window| WindowSelection {
            window: window.clone(),
            rect: window.frame,
            dock_band: false,
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn display() -> SnipRect {
        SnipRect::new(0.0, 0.0, 1512.0, 982.0)
    }

    fn window(id: u32, layer: i32, pid: i32, frame: SnipRect) -> WindowInfo {
        WindowInfo {
            id,
            pid,
            layer,
            owner: "test".to_string(),
            title: String::new(),
            frame,
        }
    }

    fn dock() -> WindowInfo {
        window(29, 20, 1275, display())
    }

    #[test]
    fn layer_whitelist_is_explicit() {
        for layer in [0, 20, 24, 25] {
            assert!(layer_allowed(layer), "{layer} 应收");
        }
        // 实测真机上出现过的层级：8 通知中心、2147483629 输入法、2147483630 光标。
        for layer in [1, 8, 19, 21, 23, 26, 1000, 2_147_483_629, 2_147_483_630] {
            assert!(!layer_allowed(layer), "{layer} 不应收");
        }
    }

    #[test]
    fn normal_window_needs_minimum_side() {
        let small = window(1, 0, 100, SnipRect::new(10.0, 10.0, 10.0, 300.0));
        assert!(!candidate_ok(&small, None));
        let edge = window(2, 0, 100, SnipRect::new(10.0, 10.0, 20.0, 20.0));
        assert!(candidate_ok(&edge, None));
    }

    #[test]
    fn system_layers_skip_minimum_side() {
        let menubar = window(7, 24, 648, SnipRect::new(0.0, 0.0, 1512.0, 10.0));
        assert!(candidate_ok(&menubar, None));
        let status_item = window(8, 25, 700, SnipRect::new(1400.0, 0.0, 10.0, 10.0));
        assert!(candidate_ok(&status_item, None));
    }

    #[test]
    fn own_overlay_layer_is_excluded_but_own_window_is_not() {
        let own_overlay = window(9, 1000, 42, SnipRect::new(0.0, 0.0, 1512.0, 982.0));
        assert!(!candidate_ok(&own_overlay, Some(42)));
        let own_page = window(10, 0, 42, SnipRect::new(100.0, 100.0, 400.0, 300.0));
        assert!(candidate_ok(&own_page, Some(42)));
    }

    #[test]
    fn hit_test_takes_frontmost_not_smallest() {
        let front = window(11, 0, 100, SnipRect::new(0.0, 0.0, 800.0, 600.0));
        let back = window(12, 0, 101, SnipRect::new(300.0, 300.0, 100.0, 100.0));
        let hit = hit_test(&[front, back], (350.0, 350.0), &display(), None).expect("命中");
        assert_eq!(hit.window.id, 11);
        assert!(!hit.dock_band);
    }

    #[test]
    fn hit_test_skips_windows_without_point() {
        let a = window(13, 0, 100, SnipRect::new(0.0, 0.0, 100.0, 100.0));
        let b = window(14, 0, 101, SnipRect::new(500.0, 500.0, 100.0, 100.0));
        assert_eq!(
            hit_test(&[a, b.clone()], (550.0, 550.0), &display(), None).map(|h| h.window.id),
            Some(14)
        );
        assert!(hit_test(&[b], (300.0, 300.0), &display(), None).is_none());
    }

    #[test]
    fn dock_band_hits_near_edge_and_returns_strip() {
        let hit = hit_test(&[dock()], (700.0, 950.0), &display(), None).expect("贴底边");
        assert!(hit.dock_band);
        assert_eq!(hit.rect, SnipRect::new(0.0, 886.0, 1512.0, 96.0));
    }

    #[test]
    fn dock_does_not_hit_in_center() {
        let hit = hit_test(&[dock()], (700.0, 500.0), &display(), None);
        assert!(hit.is_none(), "屏幕中央不应命中 Dock");
    }

    #[test]
    fn dock_band_picks_nearest_edge() {
        // 左下角：到左边 30pt 比到底边 40pt 更近。
        let hit = hit_test(&[dock()], (30.0, 942.0), &display(), None).expect("贴边");
        assert_eq!(hit.rect, SnipRect::new(0.0, 0.0, 96.0, 982.0));
        // 左上角：到顶边 10pt 最近。
        let top = hit_test(&[dock()], (30.0, 10.0), &display(), None).expect("贴顶");
        assert_eq!(top.rect, SnipRect::new(0.0, 0.0, 1512.0, 96.0));
    }

    #[test]
    fn dock_band_outside_display_is_none() {
        assert!(dock_band(&display(), (1600.0, 500.0), DOCK_EDGE_BAND).is_none());
    }

    #[test]
    fn band_does_not_win_over_window_in_middle() {
        let page = window(15, 0, 100, SnipRect::new(0.0, 0.0, 1512.0, 982.0));
        let hit = hit_test(&[page, dock()], (700.0, 500.0), &display(), None).expect("普通窗口");
        assert_eq!(hit.window.id, 15);
        assert!(!hit.dock_band);
    }
}
