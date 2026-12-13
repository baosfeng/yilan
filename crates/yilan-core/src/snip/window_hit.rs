//! 窗口检测：层级白名单、最小边长、自家覆盖层排除、Dock 贴边带。
//!
//! 白名单显式列举（0 普通 / 20 Dock / 24 菜单栏 / 25 状态栏项），其余一律不收；
//! 命中按前后序取第一个包含该点者，不按面积最小。

use crate::snip::geometry::{Edge, Point, Rect};

pub const NORMAL_LAYER: i32 = 0;
pub const DOCK_LAYER: i32 = 20;
pub const MENUBAR_LAYER: i32 = 24;
pub const STATUS_LAYER: i32 = 25;
pub const ALLOWED_LAYERS: [i32; 4] = [NORMAL_LAYER, DOCK_LAYER, MENUBAR_LAYER, STATUS_LAYER];

/// 普通窗口最小边长（pt）。
pub const MIN_WINDOW_SIDE: f64 = 20.0;
/// Dock 命中带宽度（pt）。
pub const DOCK_BAND: f64 = 96.0;
/// 自家覆盖层及以上层级不参与命中。
pub const OVERLAY_LAYER: i32 = 1000;

#[derive(Clone, Debug, PartialEq)]
pub struct WindowCandidate {
    pub id: u32,
    pub frame: Rect,
    pub pid: i32,
    pub owner: String,
    pub title: String,
    pub layer: i32,
}

impl WindowCandidate {
    /// Dock / 菜单栏 / 状态栏项：豁免最小边长。
    pub fn is_system_layer(&self) -> bool {
        matches!(self.layer, DOCK_LAYER | MENUBAR_LAYER | STATUS_LAYER)
    }
}

pub fn layer_allowed(layer: i32) -> bool {
    ALLOWED_LAYERS.contains(&layer)
}

/// 过滤：层级白名单 → 自家 overlay 层排除 → 最小边长（系统层级豁免）。
pub fn accepts(window: &WindowCandidate, own_pid: i32) -> bool {
    if !layer_allowed(window.layer) {
        return false;
    }
    if window.pid == own_pid && window.layer >= OVERLAY_LAYER {
        return false;
    }
    if window.is_system_layer() {
        return true;
    }
    window.frame.w >= MIN_WINDOW_SIDE && window.frame.h >= MIN_WINDOW_SIDE
}

/// 按传入顺序（即 CGWindowList 的前后序）取第一个命中者。
pub fn hit_test(
    windows: &[WindowCandidate],
    own_pid: i32,
    point: Point,
) -> Option<&WindowCandidate> {
    windows
        .iter()
        .find(|window| accepts(window, own_pid) && window.frame.contains(point))
}

/// Dock 贴边带：点在 96pt 带内时，按最近一条边给出整条带子；否则 None。
pub fn dock_band(screen: Rect, point: Point) -> Option<Rect> {
    let candidates = [
        (Edge::Left, point.x - screen.min_x()),
        (Edge::Right, screen.max_x() - point.x),
        (Edge::Top, point.y - screen.min_y()),
        (Edge::Bottom, screen.max_y() - point.y),
    ];
    let mut best: Option<(Edge, f64)> = None;
    for (edge, distance) in candidates {
        if best.is_none_or(|(_, current)| distance < current) {
            best = Some((edge, distance));
        }
    }
    let (edge, distance) = best?;
    if distance > DOCK_BAND {
        return None;
    }
    Some(match edge {
        Edge::Left => Rect::new(screen.min_x(), screen.min_y(), DOCK_BAND, screen.h),
        Edge::Right => Rect::new(
            screen.max_x() - DOCK_BAND,
            screen.min_y(),
            DOCK_BAND,
            screen.h,
        ),
        Edge::Top => Rect::new(screen.min_x(), screen.min_y(), screen.w, DOCK_BAND),
        Edge::Bottom => Rect::new(
            screen.min_x(),
            screen.max_y() - DOCK_BAND,
            screen.w,
            DOCK_BAND,
        ),
    })
}

/// 点选结果：Dock 命中裁成贴边带，其余取窗口 frame。
pub fn selection_for_point(
    windows: &[WindowCandidate],
    own_pid: i32,
    point: Point,
    screen: Rect,
) -> Option<Rect> {
    let hit = hit_test(windows, own_pid, point)?;
    if hit.layer == DOCK_LAYER {
        return dock_band(screen, point);
    }
    Some(hit.frame)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(id: u32, frame: Rect, pid: i32, layer: i32) -> WindowCandidate {
        WindowCandidate {
            id,
            frame,
            pid,
            owner: "App".to_string(),
            title: String::new(),
            layer,
        }
    }

    #[test]
    fn only_whitelisted_layers_are_accepted() {
        assert!(layer_allowed(0));
        assert!(layer_allowed(20));
        assert!(layer_allowed(24));
        assert!(layer_allowed(25));
        assert!(!layer_allowed(1));
        assert!(!layer_allowed(100));
        assert!(!layer_allowed(999));
    }

    #[test]
    fn normal_window_needs_minimum_side() {
        let small = window(1, Rect::new(0.0, 0.0, 19.0, 100.0), 10, NORMAL_LAYER);
        assert!(!accepts(&small, 99));
        let exact = window(2, Rect::new(0.0, 0.0, 20.0, 20.0), 10, NORMAL_LAYER);
        assert!(accepts(&exact, 99));
    }

    #[test]
    fn system_layers_exempt_minimum_side() {
        let tiny_menu = window(1, Rect::new(0.0, 0.0, 8.0, 8.0), 10, MENUBAR_LAYER);
        assert!(accepts(&tiny_menu, 99));
        let tiny_status = window(2, Rect::new(0.0, 0.0, 8.0, 8.0), 10, STATUS_LAYER);
        assert!(accepts(&tiny_status, 99));
    }

    #[test]
    fn own_overlay_is_excluded_but_own_normal_window_is_not() {
        let overlay = window(1, Rect::new(0.0, 0.0, 100.0, 100.0), 7, OVERLAY_LAYER);
        assert!(!accepts(&overlay, 7));
        let own = window(2, Rect::new(0.0, 0.0, 100.0, 100.0), 7, NORMAL_LAYER);
        assert!(accepts(&own, 7));
    }

    #[test]
    fn hit_test_uses_front_to_back_order() {
        let front = window(1, Rect::new(0.0, 0.0, 100.0, 100.0), 10, NORMAL_LAYER);
        let back = window(2, Rect::new(0.0, 0.0, 400.0, 400.0), 11, NORMAL_LAYER);
        let windows = vec![front.clone(), back];
        let hit = hit_test(&windows, 99, Point::new(10.0, 10.0)).unwrap();
        assert_eq!(hit.id, 1);
        assert_eq!(hit, &front);

        // 过滤掉第一个后落到第二个
        let windows = vec![
            window(3, Rect::new(0.0, 0.0, 5.0, 5.0), 10, NORMAL_LAYER),
            front,
        ];
        let hit = hit_test(&windows, 99, Point::new(10.0, 10.0)).unwrap();
        assert_eq!(hit.id, 1);
    }

    #[test]
    fn hit_test_returns_none_when_nothing_contains_point() {
        let windows = vec![window(1, Rect::new(0.0, 0.0, 10.0, 10.0), 10, NORMAL_LAYER)];
        assert_eq!(hit_test(&windows, 99, Point::new(500.0, 500.0)), None);
    }

    #[test]
    fn dock_selection_is_a_ninety_six_point_band() {
        let screen = Rect::new(0.0, 0.0, 1512.0, 982.0);
        let dock = window(9, screen, 20, DOCK_LAYER);
        let windows = vec![dock];

        let left = selection_for_point(&windows, 99, Point::new(48.0, 500.0), screen).unwrap();
        assert_eq!(left, Rect::new(0.0, 0.0, DOCK_BAND, 982.0));

        let bottom = selection_for_point(&windows, 99, Point::new(700.0, 950.0), screen).unwrap();
        assert_eq!(bottom, Rect::new(0.0, 982.0 - DOCK_BAND, 1512.0, DOCK_BAND));

        // 离边超过 96pt：不是 Dock 命中带
        assert_eq!(dock_band(screen, Point::new(700.0, 500.0)), None);
    }

    #[test]
    fn normal_window_selection_is_its_frame() {
        let screen = Rect::new(0.0, 0.0, 1512.0, 982.0);
        let frame = Rect::new(100.0, 120.0, 400.0, 300.0);
        let windows = vec![window(1, frame, 10, NORMAL_LAYER)];
        assert_eq!(
            selection_for_point(&windows, 99, Point::new(200.0, 200.0), screen),
            Some(frame)
        );
    }
}
