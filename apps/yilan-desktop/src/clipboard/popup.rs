//! 剪贴板底部弹出条窗口（M21.2）：独立 non-activating 浮层，贴当前工作屏底部居中。
//!
//! 形态口径（CONTRACT §5）：宽 min(1100, 86vw)、默认高 232、圆角 16（前端 CSS）、
//! 底边距 16 避开 Dock；内容由前端 `?window=clipboard-popup` 渲染同一份原型 CSS。
//! 窗口复用一次创建；热键 / 托盘唤起前记录目标 App，粘贴回到唤起前的应用。

use std::sync::mpsc::sync_channel;
use std::sync::Arc;

use tauri::window::Color;
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};

use super::ClipboardState;
use yilan_core::settings2::features::{monitor_index_at, PanelMonitor};

pub const POPUP_LABEL: &str = "clipboard-popup";
/// 条本身高 232 + 底部留白 16（与原型 CSS `.clip-bar { bottom: 16px }` 对齐，避免顶边被窗口裁掉）。
pub const DEFAULT_HEIGHT: f64 = 248.0;
/// 弹出条上沿浮层的最高窗口高度（逻辑 pt）：条上方 260 + 浮层最大 ~480 + 余量。
pub const MAX_HEIGHT: f64 = 780.0;
const MAX_WIDTH: f64 = 1100.0;
const WIDTH_RATIO: f64 = 0.86;
/// 前端监听：显示时重置搜索/浮层并刷新列表。
pub const SHOWN_EVENT: &str = "clipboard-popup:shown";
/// 前端监听：失焦（点击条外）——由前端判断是否收起。
pub const BLURRED_EVENT: &str = "clipboard-popup:blurred";
/// 前端监听：窗口高度已按浮层高度调整（仅诊断用）。
pub const SHOWN_RESIZED_EVENT: &str = "clipboard-popup:resized";

/// 计算一次浮层窗口的物理矩形（纯函数，可单测）。
/// `screen_*` 与返回值 `x/y` 为物理像素（左上原点）；`width/height` 为逻辑 pt。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PopupFrame {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[allow(clippy::too_many_arguments)]
pub fn popup_frame(
    screen_x: f64,
    screen_y: f64,
    screen_w: f64,
    screen_h: f64,
    scale: f64,
    dock_inset: f64,
    height: f64,
) -> PopupFrame {
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let screen_w_pt = screen_w / scale;
    let screen_h_pt = screen_h / scale;
    let width = MAX_WIDTH.min(screen_w_pt * WIDTH_RATIO).max(320.0);
    let available = (screen_h_pt - dock_inset - 8.0).max(DEFAULT_HEIGHT);
    let height = height.clamp(DEFAULT_HEIGHT, available).min(MAX_HEIGHT);
    let width_px = width * scale;
    let height_px = height * scale;
    let x = screen_x + (screen_w - width_px) / 2.0;
    // 窗口底边贴 visibleFrame 底（Dock 上沿）；条自身的 16px 底部留白由 CSS .clip-bar{bottom:16px} 提供。
    let bottom = screen_y + screen_h - dock_inset * scale;
    PopupFrame {
        x: x.round(),
        y: (bottom - height_px).round(),
        width,
        height,
    }
}

fn on_main<T: Send + 'static>(
    app: &AppHandle,
    work: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let (sender, receiver) = sync_channel(1);
    app.run_on_main_thread(move || {
        let _ = sender.send(work());
    })
    .ok()?;
    receiver.recv().ok()
}

/// macOS 原生行为：NonactivatingPanel + 状态栏层级（高于 Dock，低于截图浮层 1000）。
/// 不通过 `set_focus` 激活应用，避免抢走前台 App 的焦点；键盘事件经 webview 首响应者接收。
#[cfg(target_os = "macos")]
fn apply_panel_style(window: &WebviewWindow) {
    use objc2_app_kit::{
        NSStatusWindowLevel, NSWindow, NSWindowCollectionBehavior, NSWindowStyleMask,
    };
    let pointer = match window.ns_window() {
        Ok(pointer) => pointer.cast::<NSWindow>(),
        Err(error) => {
            eprintln!("yilan: 剪贴板弹出条层级设置失败：{error}");
            return;
        }
    };
    // SAFETY: 窗口存活期间指针有效；本函数只在主线程执行，只改窗口属性。
    unsafe {
        let native = &*pointer;
        native.setStyleMask(native.styleMask() | NSWindowStyleMask::NonactivatingPanel);
        native.setLevel(NSStatusWindowLevel);
        native.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::Stationary,
        );
        native.setHidesOnDeactivate(false);
    }
}

#[cfg(not(target_os = "macos"))]
fn apply_panel_style(_window: &WebviewWindow) {}

/// Dock 占用的底部高度（逻辑 pt）：按屏宽高/原点匹配 NSScreen，取 visibleFrame 底边增量。
#[cfg(target_os = "macos")]
fn dock_bottom_inset(app: &AppHandle, monitor: &tauri::Monitor) -> f64 {
    use objc2::msg_send;
    use objc2::runtime::AnyObject;
    use objc2_foundation::{NSArray, NSRect};
    let scale = monitor.scale_factor();
    let mw = monitor.size().width as f64 / scale;
    let mh = monitor.size().height as f64 / scale;
    let mx = monitor.position().x as f64 / scale;
    on_main(app, move || unsafe {
        let screens: *mut NSArray<AnyObject> = msg_send![objc2::class!(NSScreen), screens];
        if screens.is_null() {
            return 0.0;
        }
        let count: usize = msg_send![screens, count];
        for index in 0..count {
            let screen: *mut AnyObject = msg_send![screens, objectAtIndex: index];
            if screen.is_null() {
                continue;
            }
            let frame: NSRect = msg_send![screen, frame];
            if (frame.size.width - mw).abs() > 2.0
                || (frame.size.height - mh).abs() > 2.0
                || (frame.origin.x - mx).abs() > 2.0
            {
                continue;
            }
            let visible: NSRect = msg_send![screen, visibleFrame];
            return (visible.origin.y - frame.origin.y).max(0.0);
        }
        0.0
    })
    .unwrap_or(0.0)
}

#[cfg(not(target_os = "macos"))]
fn dock_bottom_inset(_app: &AppHandle, _monitor: &tauri::Monitor) -> f64 {
    0.0
}

fn monitor_rect(monitor: &tauri::Monitor) -> PanelMonitor {
    PanelMonitor {
        x: monitor.position().x as f64,
        y: monitor.position().y as f64,
        width: monitor.size().width as f64,
        height: monitor.size().height as f64,
    }
}

/// CG 点坐标（左上原点）→ 屏幕索引：把每块屏的物理矩形按自身 scale 折成点坐标再判定。
fn monitor_index_from_points(monitors: &[tauri::Monitor], x: f64, y: f64) -> Option<usize> {
    monitors.iter().position(|monitor| {
        let scale = monitor.scale_factor();
        if !scale.is_finite() || scale <= 0.0 {
            return false;
        }
        let origin_x = monitor.position().x as f64 / scale;
        let origin_y = monitor.position().y as f64 / scale;
        let width = monitor.size().width as f64 / scale;
        let height = monitor.size().height as f64 / scale;
        x >= origin_x && x < origin_x + width && y >= origin_y && y < origin_y + height
    })
}

/// 前台普通窗口（layer 0、非本进程）的中心点，CG 全局点坐标（左上原点）。
/// 依赖屏幕录制权限；未授权时 `list_windows` 返回空表 → 回落到鼠标所在屏。
#[cfg(target_os = "macos")]
fn active_window_center_points() -> Option<(f64, f64)> {
    let own_pid = std::process::id() as i32;
    let windows = yilan_platform::snip::list_windows();
    let window = windows.iter().find(|window| {
        window.layer == 0 && window.pid != own_pid && window.frame.w > 1.0 && window.frame.h > 1.0
    })?;
    Some((
        window.frame.x + window.frame.w / 2.0,
        window.frame.y + window.frame.h / 2.0,
    ))
}

#[cfg(not(target_os = "macos"))]
fn active_window_center_points() -> Option<(f64, f64)> {
    None
}

/// 当前工作屏：前台窗口所在屏 → 鼠标所在屏 → 窗口当前屏 → 主屏 → 第一块屏。
fn working_monitor(app: &AppHandle, window: &WebviewWindow) -> Option<tauri::Monitor> {
    let monitors = app.available_monitors().unwrap_or_default();
    if monitors.is_empty() {
        return None;
    }
    if let Some((x, y)) = active_window_center_points() {
        if let Some(index) = monitor_index_from_points(&monitors, x, y) {
            return monitors.into_iter().nth(index);
        }
    }
    if let Ok(point) = app.cursor_position() {
        let rects: Vec<PanelMonitor> = monitors.iter().map(monitor_rect).collect();
        if let Some(index) = monitor_index_at(&rects, point.x, point.y) {
            return monitors.into_iter().nth(index);
        }
    }
    if let Ok(Some(current)) = window.current_monitor() {
        return Some(current);
    }
    app.primary_monitor()
        .ok()
        .flatten()
        .or_else(|| monitors.into_iter().next())
}

fn layout(app: &AppHandle, window: &WebviewWindow, height: f64) {
    let Some(monitor) = working_monitor(app, window) else {
        return;
    };
    let scale = monitor.scale_factor();
    let position = monitor.position();
    let size = monitor.size();
    let dock = dock_bottom_inset(app, &monitor);
    let frame = popup_frame(
        position.x as f64,
        position.y as f64,
        size.width as f64,
        size.height as f64,
        scale,
        dock,
        height,
    );
    let _ = window.set_size(LogicalSize::new(frame.width, frame.height));
    let _ = window.set_position(PhysicalPosition::new(frame.x as i32, frame.y as i32));
}

fn ensure_window(app: &AppHandle) -> Result<WebviewWindow, String> {
    if let Some(window) = app.get_webview_window(POPUP_LABEL) {
        return Ok(window);
    }
    let window = WebviewWindowBuilder::new(
        app,
        POPUP_LABEL,
        WebviewUrl::App("index.html?window=clipboard-popup".into()),
    )
    .title("一览剪贴板")
    .inner_size(MAX_WIDTH, DEFAULT_HEIGHT)
    .decorations(false)
    .transparent(true)
    .shadow(false)
    .resizable(false)
    .visible(false)
    .focused(false)
    .skip_taskbar(true)
    .always_on_top(true)
    .visible_on_all_workspaces(true)
    .background_color(Color(0, 0, 0, 0))
    .build()
    .map_err(|error| format!("剪贴板弹出条窗口创建失败：{error}"))?;
    // 失焦只广播，是否收起由前端按当前浮层判断（选择目录 / 导入确认时不能误收）。
    let handle = app.clone();
    window.on_window_event(move |event| {
        if let tauri::WindowEvent::Focused(false) = event {
            let _ = handle.emit(BLURRED_EVENT, ());
        }
    });
    Ok(window)
}

/// 唤起（记录目标 App → 摆位 → 非激活上屏 → 通知前端刷新）。
pub fn show(app: &AppHandle, state: &Arc<ClipboardState>) {
    let window = match ensure_window(app) {
        Ok(window) => window,
        Err(error) => {
            eprintln!("yilan: {error}");
            return;
        }
    };
    // 必须在窗口成为 key window 之前记录目标 App（粘贴回到唤起前的应用）。
    state.record_target();
    layout(app, &window, DEFAULT_HEIGHT);
    let style_window = window.clone();
    let _ = on_main(app, move || apply_panel_style(&style_window));
    if window.show().is_ok() {
        // 只让 webview 成为首响应者：不调用 window.set_focus()，避免激活应用抢前台焦点。
        let webview: &tauri::Webview = window.as_ref();
        let _ = webview.set_focus();
        let _ = app.emit(SHOWN_EVENT, ());
    }
}

/// 收起（Esc / 粘贴完成 / 失焦）。保留窗口与前端状态，下一次 show 由前端刷新。
pub fn hide(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(POPUP_LABEL) {
        let _ = window.hide();
    }
}

pub fn toggle(app: &AppHandle, state: &Arc<ClipboardState>) {
    if let Some(window) = app.get_webview_window(POPUP_LABEL) {
        if window.is_visible().unwrap_or(false) {
            let _ = window.hide();
            return;
        }
    }
    show(app, state);
}

/// 前端开/关条上方浮层时调整窗口高度：底边保持固定，向上长高。
#[tauri::command]
pub fn clipboard_popup_resize(window: tauri::WebviewWindow, app: AppHandle, height: f64) {
    if window.label() != POPUP_LABEL {
        return;
    }
    let height = height.clamp(DEFAULT_HEIGHT, MAX_HEIGHT);
    if window.outer_size().is_err() {
        return;
    }
    let scale = window.scale_factor().unwrap_or(1.0);
    let before_size = window.outer_size().ok();
    let before_pos = window.outer_position().ok();
    let width_pt = before_size
        .as_ref()
        .map(|size| size.width as f64 / scale)
        .unwrap_or(MAX_WIDTH);
    let _ = window.set_size(LogicalSize::new(width_pt, height));
    if let (Some(size), Some(position)) = (before_size, before_pos) {
        let bottom = position.y as f64 + size.height as f64;
        let mut y = bottom - height * scale;
        if let Ok(Some(monitor)) = window.current_monitor() {
            let top = monitor.position().y as f64;
            if y < top {
                y = top;
            }
        }
        let _ = window.set_position(PhysicalPosition::new(position.x, y.round() as i32));
    }
    let _ = app.emit(SHOWN_RESIZED_EVENT, height);
}

#[tauri::command]
pub fn clipboard_popup_hide(app: AppHandle) {
    hide(&app);
}

#[tauri::command]
pub fn clipboard_popup_toggle(app: AppHandle, state: tauri::State<'_, Arc<ClipboardState>>) {
    toggle(&app, state.inner());
}

/// 收起弹出条并唤起主面板（空态 / 动作菜单的「打开主面板」出口）。
#[tauri::command]
pub fn clipboard_popup_open_panel(app: AppHandle) {
    hide(&app);
    crate::panel::show(&app, None, None);
}

#[tauri::command]
pub fn clipboard_popup_show(app: AppHandle, state: tauri::State<'_, Arc<ClipboardState>>) {
    show(&app, state.inner());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_is_bottom_centered_on_1280_screen() {
        let frame = popup_frame(0.0, 0.0, 1280.0, 800.0, 1.0, 0.0, DEFAULT_HEIGHT);
        assert_eq!(frame.width, 1100.0);
        assert_eq!(frame.height, 248.0);
        assert_eq!(frame.x, 90.0);
        // 窗口底 = 屏底 800，窗口高 248 = 条 232 + 底部留白 16：y = 800 - 248
        assert_eq!(frame.y, 552.0);
    }

    #[test]
    fn frame_avoids_dock_and_clamps_height() {
        let frame = popup_frame(0.0, 0.0, 1440.0, 900.0, 1.0, 70.0, 900.0);
        assert_eq!(frame.width, 1100.0);
        // 900 - 70(Dock) - 8 = 822 → 上限 780
        assert_eq!(frame.height, MAX_HEIGHT);
        assert_eq!(frame.y, 900.0 - 70.0 - MAX_HEIGHT);
    }

    #[test]
    fn width_scales_with_narrow_screens_and_retina() {
        let frame = popup_frame(0.0, 0.0, 2048.0, 1536.0, 2.0, 0.0, DEFAULT_HEIGHT);
        // 1024pt 屏 → 880.64pt 宽，物理居中：x = round((2048 - 1761.28) / 2) = 143
        assert!((frame.width - 880.64).abs() < 0.01);
        assert_eq!(frame.x, 143.0);
        assert_eq!(frame.y, 1536.0 - 248.0 * 2.0);
    }
}
