//! 窗口检测：层级白名单、最小边长、自家覆盖层排除、Dock 贴边带。
//!
//! 白名单显式列举（0 普通 / 20 Dock / 24 菜单栏 / 25 状态栏项），其余一律不收；
//! 命中按前后序取第一个包含该点者，不按面积最小。
//!
//! 覆盖层用**本屏本地点**：全局窗口 frame 先裁到屏内再减屏原点，
//! 多屏 / 副屏负坐标 / 部分出屏都走这一条路。命中与 Tab 循环是纯函数，可单测。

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
    // 小屏兜底：带子不宽于屏幕本身。
    let band_w = DOCK_BAND.min(screen.w);
    let band_h = DOCK_BAND.min(screen.h);
    Some(match edge {
        Edge::Left => Rect::new(screen.min_x(), screen.min_y(), band_w, screen.h),
        Edge::Right => Rect::new(screen.max_x() - band_w, screen.min_y(), band_w, screen.h),
        Edge::Top => Rect::new(screen.min_x(), screen.min_y(), screen.w, band_h),
        Edge::Bottom => Rect::new(screen.min_x(), screen.max_y() - band_h, screen.w, band_h),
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

/// 全局点 → 本屏本地点（减屏原点；副屏负坐标同样适用）。
pub fn to_local(point: Point, display: Rect) -> Point {
    Point::new(point.x - display.min_x(), point.y - display.min_y())
}

/// 窗口 frame 裁到屏内，再转本屏本地点；与屏不相交或裁剪后不足 1pt 返回 None。
pub fn clip_to_display(frame: Rect, display: Rect) -> Option<Rect> {
    let clipped = frame.intersection(display)?;
    if clipped.w < 1.0 || clipped.h < 1.0 {
        return None;
    }
    Some(Rect::new(
        clipped.min_x() - display.min_x(),
        clipped.min_y() - display.min_y(),
        clipped.w,
        clipped.h,
    ))
}

/// 本屏候选：过滤（层级白名单 / 自家覆盖层 / 最小边长）→ 裁到屏内 → 本地点，
/// **保持传入的前后序**（CGWindowList 顶到底）。
pub fn display_candidates(
    windows: &[WindowCandidate],
    own_pid: i32,
    display: Rect,
) -> Vec<WindowCandidate> {
    windows
        .iter()
        .filter(|window| accepts(window, own_pid))
        .filter_map(|window| {
            let frame = clip_to_display(window.frame, display)?;
            Some(WindowCandidate {
                frame,
                ..window.clone()
            })
        })
        .collect()
}

/// 一次命中：候选下标（供 Tab 循环）+ 最终选区（本地点）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowPick {
    pub index: usize,
    pub rect: Rect,
    pub dock: bool,
}

/// 本地点命中：整屏 Dock 容器只在 96pt 贴边带内命中，其余按前后序取第一个包含该点者。
pub fn pick_local(
    candidates: &[WindowCandidate],
    point: Point,
    screen: Rect,
) -> Option<WindowPick> {
    if let Some((index, _)) = candidates
        .iter()
        .enumerate()
        .find(|(_, window)| window.layer == DOCK_LAYER)
    {
        if let Some(rect) = dock_band(screen, point) {
            return Some(WindowPick {
                index,
                rect,
                dock: true,
            });
        }
    }
    candidates
        .iter()
        .enumerate()
        .filter(|(_, window)| window.layer != DOCK_LAYER)
        .find(|(_, window)| window.frame.contains(point))
        .map(|(index, window)| WindowPick {
            index,
            rect: window.frame,
            dock: false,
        })
}

/// Tab 循环：current 为 None 时正向从 0 开始、反向从末尾开始；空表返回 None。
pub fn cycle(current: Option<usize>, len: usize, step: isize) -> Option<usize> {
    if len == 0 {
        return None;
    }
    let len = len as isize;
    let start = match current {
        Some(index) => index as isize,
        None if step >= 0 => -1,
        None => 0,
    };
    Some((start + step).rem_euclid(len) as usize)
}

/// 命中层级：窗口 / 控件（Tab 在两层间切）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Window,
    Control,
}

impl Target {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Window => "window",
            Self::Control => "control",
        }
    }
}

/// Tab 切层：窗口 ⇄ 控件。
pub fn toggle_layer(layer: Target) -> Target {
    match layer {
        Target::Window => Target::Control,
        Target::Control => Target::Window,
    }
}

/// AX 控件候选（坐标空间由调用方与窗口候选统一；白名单已由平台过滤）。
#[derive(Clone, Debug, PartialEq)]
pub struct ControlCandidate {
    pub role: String,
    pub title: String,
    pub frame: Rect,
}

/// 一次层级命中的结果：最终选区 + 命中的窗口下标 + 控件（仅控件命中）。
#[derive(Clone, Debug, PartialEq)]
pub struct TargetHit {
    pub target: Target,
    pub rect: Rect,
    pub window_index: Option<usize>,
    pub window_rect: Option<Rect>,
    pub control: Option<ControlCandidate>,
}

/// 控件框夹到屏幕（与命中的窗口相交时再夹到窗口内）；无效或不足 1pt 返回 None。
///
/// 与窗口完全不相交时保留屏幕内裁剪：菜单 / 弹出控件所在的窗口可能不在窗口列表口径内。
pub fn clip_control(frame: Rect, window: Option<Rect>, display: Rect) -> Option<Rect> {
    if !frame.x.is_finite() || !frame.y.is_finite() || !frame.w.is_finite() || !frame.h.is_finite()
    {
        return None;
    }
    let in_display = frame.intersection(display)?;
    if in_display.w < 1.0 || in_display.h < 1.0 {
        return None;
    }
    if let Some(window) = window {
        if let Some(in_window) = in_display.intersection(window) {
            if in_window.w >= 1.0 && in_window.h >= 1.0 {
                return Some(in_window);
            }
        }
    }
    Some(in_display)
}

/// 按点命中：窗口层走既有 pick_local；控件层优先有效控件，否则回退窗口层。
pub fn hit_target(
    candidates: &[WindowCandidate],
    point: Point,
    screen: Rect,
    control: Option<&ControlCandidate>,
    layer: Target,
) -> Option<TargetHit> {
    let window_pick = pick_local(candidates, point, screen);
    if layer == Target::Control {
        if let Some(control) = control {
            if control.frame.contains(point) {
                if let Some(rect) =
                    clip_control(control.frame, window_pick.map(|pick| pick.rect), screen)
                {
                    if rect.contains(point) {
                        return Some(TargetHit {
                            target: Target::Control,
                            rect,
                            window_index: window_pick.map(|pick| pick.index),
                            window_rect: window_pick.map(|pick| pick.rect),
                            control: Some(control.clone()),
                        });
                    }
                }
            }
        }
    }
    window_pick.map(|pick| TargetHit {
        target: Target::Window,
        rect: pick.rect,
        window_index: Some(pick.index),
        window_rect: Some(pick.rect),
        control: None,
    })
}

/// 区域裁到边界内并归一；宽/高 < 1pt 或非有限值返回 None。
pub fn normalize_region(rect: Rect, bounds: Rect) -> Option<Rect> {
    if !rect.x.is_finite() || !rect.y.is_finite() || !rect.w.is_finite() || !rect.h.is_finite() {
        return None;
    }
    let clipped = rect.intersection(bounds)?;
    (clipped.w >= 1.0 && clipped.h >= 1.0).then_some(clipped)
}

/// 两个区域是否相同（四边差 < 0.5pt；同一目标的重复命中/像素取整差）。
pub fn same_region(a: Rect, b: Rect) -> bool {
    (a.x - b.x).abs() < 0.5
        && (a.y - b.y).abs() < 0.5
        && (a.w - b.w).abs() < 0.5
        && (a.h - b.h).abs() < 0.5
}

/// 累积：裁到边界内，重复（同区域）不追加。
pub fn add_region(regions: &[Rect], rect: Rect, bounds: Rect) -> Vec<Rect> {
    let Some(region) = normalize_region(rect, bounds) else {
        return regions.to_vec();
    };
    if regions.iter().any(|item| same_region(*item, region)) {
        return regions.to_vec();
    }
    let mut out = regions.to_vec();
    out.push(region);
    out
}

/// Shift+click 切换：已存在（同区域）则移除，否则追加。
pub fn toggle_region(regions: &[Rect], rect: Rect, bounds: Rect) -> Vec<Rect> {
    let Some(region) = normalize_region(rect, bounds) else {
        return regions.to_vec();
    };
    match regions.iter().position(|item| same_region(*item, region)) {
        Some(index) => remove_region_at(regions, index),
        None => {
            let mut out = regions.to_vec();
            out.push(region);
            out
        }
    }
}

/// 按下标移除（越界原样返回）。
pub fn remove_region_at(regions: &[Rect], index: usize) -> Vec<Rect> {
    regions
        .iter()
        .enumerate()
        .filter(|(position, _)| *position != index)
        .map(|(_, rect)| *rect)
        .collect()
}

/// 批量归一（桌面命令入口用）：裁到边界、丢 <1pt、去重并保持顺序。
pub fn clamp_regions(regions: &[Rect], bounds: Rect) -> Vec<Rect> {
    let mut out: Vec<Rect> = Vec::new();
    for rect in regions {
        let Some(region) = normalize_region(*rect, bounds) else {
            continue;
        };
        if out.iter().any(|item| same_region(*item, region)) {
            continue;
        }
        out.push(region);
    }
    out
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

    #[test]
    fn clip_to_display_clips_and_localizes() {
        let display = Rect::new(0.0, 0.0, 1512.0, 982.0);
        // 全部在屏内：只减原点
        assert_eq!(
            clip_to_display(Rect::new(100.0, 120.0, 400.0, 300.0), display),
            Some(Rect::new(100.0, 120.0, 400.0, 300.0))
        );
        // 部分出屏：裁到屏内
        assert_eq!(
            clip_to_display(Rect::new(-50.0, -20.0, 200.0, 100.0), display),
            Some(Rect::new(0.0, 0.0, 150.0, 80.0))
        );
        // 完全不相交
        assert_eq!(
            clip_to_display(Rect::new(2000.0, 0.0, 100.0, 100.0), display),
            None
        );
    }

    #[test]
    fn clip_to_display_handles_negative_secondary_screen() {
        // 副屏在左侧：全局 x 为负；窗口一半在主屏外
        let secondary = Rect::new(-1280.0, 0.0, 1280.0, 800.0);
        assert_eq!(
            clip_to_display(Rect::new(-100.0, 100.0, 300.0, 200.0), secondary),
            Some(Rect::new(1180.0, 100.0, 100.0, 200.0))
        );
        assert_eq!(
            to_local(Point::new(-1280.0, 0.0), secondary),
            Point::new(0.0, 0.0)
        );
    }

    #[test]
    fn display_candidates_filter_clip_and_keep_z_order() {
        let display = Rect::new(100.0, 50.0, 1000.0, 800.0);
        let windows = vec![
            window(1, Rect::new(120.0, 70.0, 400.0, 300.0), 10, NORMAL_LAYER),
            // 太小，过滤
            window(2, Rect::new(200.0, 100.0, 10.0, 10.0), 10, NORMAL_LAYER),
            // 层 1 不收
            window(3, Rect::new(200.0, 100.0, 50.0, 50.0), 10, 1),
            // 自家覆盖层，过滤
            window(4, Rect::new(100.0, 50.0, 1000.0, 800.0), 7, OVERLAY_LAYER),
            // 部分出屏，裁到屏内
            window(5, Rect::new(900.0, 700.0, 400.0, 300.0), 11, NORMAL_LAYER),
            // 完全不相交，过滤
            window(6, Rect::new(2000.0, 0.0, 300.0, 300.0), 11, NORMAL_LAYER),
        ];
        let candidates = display_candidates(&windows, 7, display);
        assert_eq!(
            candidates.iter().map(|item| item.id).collect::<Vec<_>>(),
            vec![1, 5]
        );
        assert_eq!(candidates[0].frame, Rect::new(20.0, 20.0, 400.0, 300.0));
        assert_eq!(candidates[1].frame, Rect::new(800.0, 650.0, 200.0, 150.0));
    }

    #[test]
    fn pick_local_takes_frontmost_and_dock_band() {
        let screen = Rect::new(0.0, 0.0, 1512.0, 982.0);
        let candidates = vec![
            window(1, Rect::new(100.0, 100.0, 400.0, 300.0), 10, NORMAL_LAYER),
            window(2, Rect::new(300.0, 200.0, 400.0, 300.0), 11, NORMAL_LAYER),
            window(9, Rect::new(0.0, 0.0, 1512.0, 982.0), 20, DOCK_LAYER),
        ];
        let front = pick_local(&candidates, Point::new(350.0, 250.0), screen).unwrap();
        assert_eq!(front.index, 0);
        assert!(!front.dock);
        let band = pick_local(&candidates, Point::new(700.0, 950.0), screen).unwrap();
        assert_eq!(band.index, 2);
        assert!(band.dock);
        assert_eq!(band.rect, Rect::new(0.0, 886.0, 1512.0, 96.0));
        // 中央没有普通窗口时（被裁到屏内的空区）不命中
        assert_eq!(
            pick_local(&candidates[..2], Point::new(10.0, 10.0), screen),
            None
        );
    }

    #[test]
    fn cycle_wraps_both_directions() {
        assert_eq!(cycle(None, 0, 1), None);
        assert_eq!(cycle(None, 3, 1), Some(0));
        assert_eq!(cycle(Some(2), 3, 1), Some(0));
        assert_eq!(cycle(Some(0), 3, -1), Some(2));
        assert_eq!(cycle(None, 3, -1), Some(2));
        assert_eq!(cycle(Some(1), 1, 1), Some(0));
    }

    fn control(role: &str, frame: Rect) -> ControlCandidate {
        ControlCandidate {
            role: role.to_string(),
            title: "控件".to_string(),
            frame,
        }
    }

    #[test]
    fn toggle_layer_switches_between_window_and_control() {
        assert_eq!(toggle_layer(Target::Window), Target::Control);
        assert_eq!(toggle_layer(Target::Control), Target::Window);
        assert_eq!(Target::Window.as_str(), "window");
        assert_eq!(Target::Control.as_str(), "control");
    }

    #[test]
    fn control_layer_prefers_control_and_clips_to_window() {
        let screen = Rect::new(0.0, 0.0, 1512.0, 982.0);
        let frame = Rect::new(100.0, 100.0, 400.0, 300.0);
        let candidates = vec![window(1, frame, 10, NORMAL_LAYER)];
        // 控件框右侧超出窗口（窗口 right=500），夹到窗口内。
        let hit_control = control("AXButton", Rect::new(420.0, 120.0, 200.0, 40.0));
        let hit = hit_target(
            &candidates,
            Point::new(430.0, 130.0),
            screen,
            Some(&hit_control),
            Target::Control,
        )
        .expect("控件命中");
        assert_eq!(hit.target, Target::Control);
        assert_eq!(hit.rect, Rect::new(420.0, 120.0, 80.0, 40.0));
        assert_eq!(hit.window_index, Some(0));
        assert_eq!(hit.window_rect, Some(frame));
        assert_eq!(
            hit.control.as_ref().map(|item| item.role.as_str()),
            Some("AXButton")
        );
    }

    #[test]
    fn clip_control_clips_to_display_when_outside_window_or_menu() {
        let screen = Rect::new(0.0, 0.0, 1512.0, 982.0);
        assert_eq!(
            clip_control(Rect::new(1400.0, 900.0, 200.0, 200.0), None, screen),
            Some(Rect::new(1400.0, 900.0, 112.0, 82.0))
        );
        // 与窗口不相交（弹出菜单）时只裁屏，不被错误夹没。
        assert_eq!(
            clip_control(
                Rect::new(600.0, 600.0, 100.0, 30.0),
                Some(Rect::new(100.0, 100.0, 400.0, 300.0)),
                screen
            ),
            Some(Rect::new(600.0, 600.0, 100.0, 30.0))
        );
        // 完全在外 / 非有限 / 不足 1pt → None。
        assert_eq!(
            clip_control(Rect::new(2000.0, 0.0, 10.0, 10.0), None, screen),
            None
        );
        assert_eq!(
            clip_control(Rect::new(10.0, 10.0, 0.5, 10.0), None, screen),
            None
        );
        assert_eq!(
            clip_control(Rect::new(f64::NAN, 10.0, 10.0, 10.0), None, screen),
            None
        );
    }

    #[test]
    fn control_layer_falls_back_to_window_without_valid_control() {
        let screen = Rect::new(0.0, 0.0, 1512.0, 982.0);
        let frame = Rect::new(100.0, 100.0, 400.0, 300.0);
        let candidates = vec![window(1, frame, 10, NORMAL_LAYER)];
        let point = Point::new(200.0, 200.0);
        // 无控件（未授权 / 失败）→ 窗口。
        let hit = hit_target(&candidates, point, screen, None, Target::Control).unwrap();
        assert_eq!(hit.target, Target::Window);
        assert_eq!(hit.rect, frame);
        assert!(hit.control.is_none());
        // 控件框不含当前点 → 窗口。
        let miss = control("AXButton", Rect::new(500.0, 500.0, 40.0, 20.0));
        let hit = hit_target(&candidates, point, screen, Some(&miss), Target::Control).unwrap();
        assert_eq!(hit.target, Target::Window);
        assert_eq!(hit.rect, frame);
        // 控件框完全在屏外（裁剪失败）→ 窗口。
        let outside = control("AXButton", Rect::new(2000.0, 2000.0, 40.0, 20.0));
        let hit = hit_target(&candidates, point, screen, Some(&outside), Target::Control).unwrap();
        assert_eq!(hit.target, Target::Window);
        // window 层忽略控件。
        let inside = control("AXButton", Rect::new(150.0, 150.0, 80.0, 30.0));
        let hit = hit_target(&candidates, point, screen, Some(&inside), Target::Window).unwrap();
        assert_eq!(hit.target, Target::Window);
        assert_eq!(hit.rect, frame);
    }

    #[test]
    fn multi_regions_accumulate_dedupe_toggle_and_remove() {
        let bounds = Rect::new(0.0, 0.0, 1512.0, 982.0);
        let first = Rect::new(10.0, 20.0, 100.0, 80.0);
        let second = Rect::new(200.0, 40.0, 150.0, 90.0);
        let regions = add_region(&[], first, bounds);
        assert_eq!(regions, vec![first]);
        // 重复（含亚像素差）不追加。
        let duplicate = Rect::new(10.2, 20.1, 99.9, 80.2);
        assert_eq!(add_region(&regions, duplicate, bounds), vec![first]);
        let regions = add_region(&regions, second, bounds);
        assert_eq!(regions, vec![first, second]);
        // toggle：已存在则移除。
        let toggled = toggle_region(&regions, first, bounds);
        assert_eq!(toggled, vec![second]);
        assert_eq!(toggle_region(&toggled, second, bounds), Vec::<Rect>::new());
        // 越界裁剪、过小丢弃、越界移除原样。
        let clipped = add_region(&[], Rect::new(-50.0, -20.0, 100.0, 60.0), bounds);
        assert_eq!(clipped, vec![Rect::new(0.0, 0.0, 50.0, 40.0)]);
        assert_eq!(
            add_region(&regions, Rect::new(0.0, 0.0, 0.5, 0.5), bounds),
            regions
        );
        assert_eq!(remove_region_at(&regions, 0), vec![second]);
        assert_eq!(remove_region_at(&regions, 99), regions);
        // 批量归一：保持顺序、去重、丢非法。
        assert_eq!(
            clamp_regions(
                &[
                    second,
                    Rect::new(0.0, 0.0, 0.5, 0.5),
                    first,
                    duplicate,
                    second
                ],
                bounds
            ),
            vec![second, first]
        );
    }
}
