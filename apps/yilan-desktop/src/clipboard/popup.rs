//! 剪贴板底部弹出条窗口（M21.2）：独立 non-activating 浮层，贴当前工作屏底部居中。
//!
//! 形态口径（CONTRACT §5）：宽 min(1100, 86vw)、默认高 232、圆角 16（前端 CSS）、
//! 底边距 16 避开 Dock；内容由前端 `?window=clipboard-popup` 渲染同一份原型 CSS。
//! 窗口复用一次创建；热键 / 托盘唤起前记录目标 App，粘贴回到唤起前的应用。

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::sync_channel;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use tauri::window::Color;
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};

use super::ClipboardState;
use crate::settings::SettingsStore;
use yilan_core::settings2::features::{
    monitor_index_at, panel_origin_from_ratio, parse_panel_position, pick_last_position_monitor,
    pick_panel_monitor, PanelMonitor,
};
use yilan_core::settings2::SettingsV2;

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

/// 弹窗摆屏选屏（纯函数）：按 `clipboard.panelPosition` 选屏。
/// 返回（屏幕索引, 是否按 `panel.lastPosition` 中心比例摆位）；未知档按 cursorScreen 语义。
pub(crate) fn popup_monitor_index(
    position: &str,
    cursor: Option<usize>,
    main: Option<usize>,
    active: Option<usize>,
    last: Option<usize>,
    fallback: Option<usize>,
    count: usize,
) -> Option<(usize, bool)> {
    if position == "lastPosition" {
        let index = pick_last_position_monitor(last, cursor, main, fallback, count)?;
        return Some((index, true));
    }
    let index = pick_panel_monitor(position, cursor, main, active, fallback, count)?;
    Some((index, false))
}

/// 弹窗矩形（纯函数）：默认贴目标屏底部居中；`last_position` 有值时按保存的中心比例摆位并夹进屏内。
pub(crate) fn popup_frame_for(
    screen: PanelMonitor,
    scale: f64,
    dock_inset: f64,
    height: f64,
    last_position: Option<(f64, f64)>,
) -> PopupFrame {
    let base = popup_frame(
        screen.x,
        screen.y,
        screen.width,
        screen.height,
        scale,
        dock_inset,
        height,
    );
    let Some((nx, ny)) = last_position else {
        return base;
    };
    let safe_scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let (x, y) = panel_origin_from_ratio(
        nx,
        ny,
        base.width * safe_scale,
        base.height * safe_scale,
        screen,
    );
    PopupFrame {
        x: x.round(),
        y: y.round(),
        ..base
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

/// 摆位：按 `clipboard.panelPosition` 选屏（与主面板同一套 core 纯函数），再按档位定矩形。
/// cursorScreen / mainScreen / activeWindow 贴底居中；lastPosition 用 `panel.lastPosition`
/// 的中心比例 + 弹窗上次所在屏。不新增位置键。
fn layout(app: &AppHandle, window: &WebviewWindow, height: f64) {
    let settings = current_settings(app);
    let monitors = app.available_monitors().unwrap_or_default();
    let rects: Vec<PanelMonitor> = monitors.iter().map(monitor_rect).collect();
    if rects.is_empty() {
        eprintln!("yilan: 剪贴板弹窗摆位失败：没有可用屏幕");
        return;
    }
    let cursor_index = app
        .cursor_position()
        .ok()
        .and_then(|point| monitor_index_at(&rects, point.x, point.y));
    let main_index = app.primary_monitor().ok().flatten().and_then(|primary| {
        let position = primary.position();
        let size = primary.size();
        monitors.iter().position(|monitor| {
            monitor.position().x == position.x
                && monitor.position().y == position.y
                && monitor.size().width == size.width
                && monitor.size().height == size.height
        })
    });
    let active_index =
        active_window_center_points().and_then(|(x, y)| monitor_index_from_points(&monitors, x, y));
    let last_index = window.outer_position().ok().and_then(|position| {
        let size = window.outer_size().ok()?;
        monitor_index_at(
            &rects,
            position.x as f64 + size.width as f64 / 2.0,
            position.y as f64 + size.height as f64 / 2.0,
        )
    });
    let Some((index, last_position_mode)) = popup_monitor_index(
        &settings.clipboard.panel_position,
        cursor_index,
        main_index,
        active_index,
        last_index,
        cursor_index,
        monitors.len(),
    ) else {
        return;
    };
    let monitor = &monitors[index];
    let scale = monitor.scale_factor();
    let dock = dock_bottom_inset(app, monitor);
    let ratio = last_position_mode
        .then(|| parse_panel_position(&settings.panel.last_position).unwrap_or((0.5, 0.5)));
    let frame = popup_frame_for(rects[index], scale, dock, height, ratio);
    let _ = window.set_size(LogicalSize::new(frame.width, frame.height));
    let _ = window.set_position(PhysicalPosition::new(frame.x as i32, frame.y as i32));
}

fn current_settings(app: &AppHandle) -> SettingsV2 {
    app.try_state::<Arc<SettingsStore>>()
        .map(|store| store.current())
        .unwrap_or_default()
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
            // 粘贴后保持打开（D7）：激活目标 App 引起的这一次失焦不通知前端收起；下一次失焦照常广播。
            if consume_blur_suppression() {
                return;
            }
            let _ = handle.emit(BLURRED_EVENT, ());
        }
    });
    Ok(window)
}

/// 粘贴后保持打开：激活目标 App 前调用，短窗口内的一次失焦不广播 `BLURRED_EVENT`。
/// 存过期时刻而不是布尔：失焦事件没来时自动失效，不会吞掉下一次正常失焦收起。
static SUPPRESS_BLUR_UNTIL_MS: AtomicU64 = AtomicU64::new(0);

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

fn blur_suppressed(until_ms: u64, now_ms: u64) -> bool {
    until_ms != 0 && now_ms <= until_ms
}

pub(crate) fn suppress_next_blur() {
    SUPPRESS_BLUR_UNTIL_MS.store(now_ms() + 1_500, Ordering::SeqCst);
}

fn consume_blur_suppression() -> bool {
    let until = SUPPRESS_BLUR_UNTIL_MS.swap(0, Ordering::SeqCst);
    blur_suppressed(until, now_ms())
}

/// 剪贴板弹出条取键：NonactivatingPanel 可以在不激活应用的前提下成为 key window；
/// 不做 makeKeyWindow 时窗口可见但 Esc / 快捷键不会进 webview。
fn focus_popup_window(window: &WebviewWindow) {
    #[cfg(target_os = "macos")]
    {
        use objc2_app_kit::NSWindow;
        if let Ok(pointer) = window.ns_window() {
            // SAFETY: 窗口存活；调用方在原生主线程。
            unsafe {
                let native = &*pointer.cast::<NSWindow>();
                native.makeKeyWindow();
            }
        }
    }
    let webview: &tauri::Webview = window.as_ref();
    let _ = webview.set_focus();
}

/// 粘贴后保持打开：把键盘焦点还给仍可见的弹窗 webview（不调用 window.set_focus，不激活本应用）。
pub(crate) fn refocus_after_paste(app: &AppHandle) {
    let Some(window) = app.get_webview_window(POPUP_LABEL) else {
        return;
    };
    if !window.is_visible().unwrap_or(false) {
        return;
    }
    let _ = on_main(app, move || focus_popup_window(&window));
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
        // NonactivatingPanel：makeKeyWindow 让键盘事件进来，webview 做第一响应者；不激活应用、不抢前台焦点。
        let focus_window = window.clone();
        let _ = on_main(app, move || focus_popup_window(&focus_window));
        eprintln!(
            "yilan: 剪贴板弹窗已显示 visible={} size={:?} pos={:?}",
            window.is_visible().unwrap_or(false),
            window.outer_size().ok(),
            window.outer_position().ok()
        );
        let _ = app.emit(SHOWN_EVENT, ());
    } else {
        eprintln!("yilan: 剪贴板弹窗 show 失败");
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

    #[test]
    fn popup_monitor_follows_panel_position_setting() {
        // cursor 0 / main 1 / active 0 / last 1
        assert_eq!(
            popup_monitor_index("cursorScreen", Some(0), Some(1), Some(0), Some(1), None, 2),
            Some((0, false))
        );
        assert_eq!(
            popup_monitor_index("mainScreen", Some(0), Some(1), Some(0), Some(1), None, 2),
            Some((1, false))
        );
        assert_eq!(
            popup_monitor_index("activeWindow", Some(1), Some(1), Some(0), Some(1), None, 2),
            Some((0, false))
        );
        assert_eq!(
            popup_monitor_index("lastPosition", Some(0), Some(1), Some(0), Some(1), None, 2),
            Some((1, true))
        );
        // 回落：前台窗口缺失 → 鼠标屏；越界索引 → 回落；未知档按 cursorScreen 语义
        assert_eq!(
            popup_monitor_index("activeWindow", Some(0), Some(1), None, None, None, 2),
            Some((0, false))
        );
        assert_eq!(
            popup_monitor_index("mainScreen", None, Some(9), None, None, Some(1), 2),
            Some((1, false))
        );
        assert_eq!(
            popup_monitor_index("elsewhere", Some(1), Some(0), None, None, None, 2),
            Some((1, false))
        );
        assert_eq!(
            popup_monitor_index("cursorScreen", None, None, None, None, None, 0),
            None
        );
    }

    #[test]
    fn last_position_places_popup_at_saved_screen_ratio() {
        let screen = PanelMonitor {
            x: 0.0,
            y: 0.0,
            width: 1280.0,
            height: 800.0,
        };
        let frame = popup_frame_for(screen, 1.0, 0.0, DEFAULT_HEIGHT, Some((0.5, 0.5)));
        assert_eq!(frame.width, 1100.0);
        assert_eq!(frame.height, 248.0);
        // 中心比例 0.5,0.5 → 居中；与默认贴底不同
        assert_eq!(frame.x, 90.0);
        assert_eq!(frame.y, 276.0);
        let base = popup_frame_for(screen, 1.0, 0.0, DEFAULT_HEIGHT, None);
        assert_eq!((base.x, base.y), (90.0, 552.0));
        // 副屏（负坐标）比例按所在屏计算
        let left = PanelMonitor {
            x: -1920.0,
            y: 0.0,
            width: 1920.0,
            height: 1080.0,
        };
        let frame = popup_frame_for(left, 1.0, 0.0, DEFAULT_HEIGHT, Some((0.5, 0.5)));
        assert_eq!(frame.x, -1510.0);
        assert_eq!(frame.y, 416.0);
        // 比例越界：整块夹进目标屏
        let frame = popup_frame_for(screen, 1.0, 0.0, DEFAULT_HEIGHT, Some((1.0, 1.0)));
        assert_eq!((frame.x, frame.y), (180.0, 552.0));
    }

    #[test]
    fn blur_suppression_expires_after_window() {
        assert!(blur_suppressed(1_500, 1_000));
        assert!(!blur_suppressed(999, 1_000));
        assert!(!blur_suppressed(0, 1_000));
    }
}
