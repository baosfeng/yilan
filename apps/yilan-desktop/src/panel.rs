use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use tauri::{
    App, AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, PhysicalPosition, State,
    WebviewUrl, WebviewWindowBuilder,
};
use yilan_core::settings2::features::{
    clamp_panel_origin, effective_panel_height, format_panel_position, monitor_index_at,
    normalize_panel_position, panel_origin_from_ratio, parse_panel_position,
    pick_last_position_monitor, pick_panel_monitor, ClipboardSettings, PanelMonitor,
};

pub const PANEL_LABEL: &str = "panel";
/// M18 紧凑主面板：432×560（原 520×620），内容区 432×500。
pub const PANEL_WIDTH: f64 = 432.0;
pub const PANEL_HEIGHT: f64 = 560.0;

/// 面板最近一次已投递的可见性：显式 hide、失焦隐藏、前端 hide 多路径汇合去重。
static PANEL_VISIBLE: AtomicBool = AtomicBool::new(false);

/// 托盘图标下沿到面板的间距（物理像素，沿用旧行为）。
const TRAY_GAP: f64 = 6.0;
/// 热键唤起时面板距屏幕下沿的间距（物理像素，沿用旧行为）。
const BOTTOM_GAP: f64 = 8.0;

pub fn create(app: &App) -> tauri::Result<()> {
    // 开发/截图：YILAN_INITIAL_TAB=system 可直达指定页。
    let tab = std::env::var("YILAN_INITIAL_TAB").unwrap_or_default();
    let detail = std::env::var("YILAN_INITIAL_DETAIL").unwrap_or_default();
    let screen = std::env::var("YILAN_INITIAL_SCREEN").unwrap_or_default();
    let mut query: Vec<String> = Vec::new();
    if !tab.is_empty() {
        query.push(format!("tab={tab}"));
    }
    if !detail.is_empty() {
        query.push(format!("detail={detail}"));
    }
    if !screen.is_empty() {
        query.push(format!("screen={screen}"));
    }
    // 开发/截图逃生口：YILAN_INITIAL_QUERY="range=days7&detail=cache" 原样拼进 URL。
    if let Ok(extra) = std::env::var("YILAN_INITIAL_QUERY") {
        if !extra.is_empty() {
            query.push(extra);
        }
    }
    let url = if query.is_empty() {
        "index.html".to_string()
    } else {
        format!("index.html?{}", query.join("&"))
    };
    let win = WebviewWindowBuilder::new(app, PANEL_LABEL, WebviewUrl::App(url.into()))
        .title("一览")
        .inner_size(PANEL_WIDTH, PANEL_HEIGHT)
        .decorations(false)
        .transparent(true)
        .resizable(false)
        .visible(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .build()?;

    // 原生毛玻璃：前端 `.panel` 只需半透明叠色，壁纸模糊由 NSVisualEffectView 提供。
    crate::window_effects::apply_panel_material(&win);
    // 启动时按 appearance.theme 设定原生外观（system → 跟随系统）。
    crate::window_effects::sync_theme(app.handle());

    // 面板失焦由 lib.rs 的窗口事件隐藏；这里监听同一窗口事件，同步可见性并投递「收起」。
    // 显式 hide（panel::hide）与前端 getCurrentWindow().hide() 也都会触发 Focused(false)。
    let handle = app.handle().clone();
    win.on_window_event(move |event| {
        if let tauri::WindowEvent::Focused(false) = event {
            notify_visibility(&handle, false);
        }
    });

    #[cfg(target_os = "macos")]
    {
        win.set_visible_on_all_workspaces(true)?;
    }

    // 开发/截图自检：YILAN_PANEL_AUTOSHOW=1 时直接居中显示，免去点托盘。
    if std::env::var("YILAN_PANEL_AUTOSHOW").is_ok() {
        // 固定到左上角，便于截图自检时稳定裁剪。
        let _ = win.set_position(LogicalPosition::new(80.0, 80.0));
        let _ = win.show();
        let _ = win.set_focus();
    }

    Ok(())
}

/// 面板这次从哪里唤起：决定定位锚点。
#[derive(Clone, Copy)]
enum Anchor<'a> {
    /// 托盘图标矩形（点击事件带，或菜单事件用托盘当前位置兜底）：贴其下沿居中。
    Tray(&'a tauri::Rect),
    /// 全局热键：目标屏底部居中（既有行为）。
    Bottom,
    /// 拿不到托盘矩形：位置不动（既有行为），只应用尺寸。
    Keep,
}

/// 从托盘菜单 / 热键打开面板：记目标 App → 应用 `clipboard.panel*` 设置 → 摆位 →（可选）切页签 → 上屏聚焦。
/// 上屏成功后按 `clipboard.captureMode`（仅 on_demand）触发一次按需采集。
///
/// 页签走 URL query（`?tab=`，前端启动时读）而不是 IPC 事件：面板窗口在应用启动时就建好了，
/// 事件在 webview 挂载前发出会直接丢掉，页面会停在默认页；query 则是首帧即目标页。
pub fn show(app: &AppHandle, rect: Option<tauri::Rect>, tab: Option<&str>) {
    let Some(window) = app.get_webview_window(PANEL_LABEL) else {
        return;
    };

    // 面板成为 key window 前记录目标 App（粘贴栈 / 合成粘贴要用）。
    if let Some(state) = app.try_state::<Arc<crate::clipboard::ClipboardState>>() {
        state.record_target();
    }

    // 托盘图标矩形：点击事件里带，菜单事件里拿不到，用托盘当前位置兜底。
    let rect = rect.or_else(|| {
        app.tray_by_id(crate::tray::TRAY_ID)
            .and_then(|tray| tray.rect().ok().flatten())
    });
    let clipboard_page = is_clipboard_tab(tab, &current_tab(&window));
    let anchor = match rect.as_ref() {
        Some(rect) => Anchor::Tray(rect),
        None => Anchor::Keep,
    };
    apply_geometry(app, &window, anchor, clipboard_page);

    if let Some(tab) = tab {
        navigate_tab(&window, tab);
    }

    if window.show().is_ok() {
        let _ = window.set_focus();
        notify_visibility(app, true);
        crate::clipboard::capture::capture_on_panel_open(app);
    }
}

/// 全局热键唤起（调用方已 `record_target`）：沿用目标屏底部居中，应用 `clipboard.panel*` 设置。
pub fn show_from_hotkey(app: &AppHandle) {
    let Some(window) = app.get_webview_window(PANEL_LABEL) else {
        return;
    };
    let clipboard_page = current_tab(&window) == "clipboard";
    apply_geometry(app, &window, Anchor::Bottom, clipboard_page);
    if window.show().is_ok() {
        let _ = window.set_focus();
        notify_visibility(app, true);
        crate::clipboard::capture::capture_on_panel_open(app);
    }
}

/// 收起面板（托盘开关 / 热键开关 / 粘贴后收起共用）：隐藏并同步投递 `panelToggle`。
pub fn hide(app: &AppHandle) {
    let Some(window) = app.get_webview_window(PANEL_LABEL) else {
        return;
    };
    if window.hide().is_ok() {
        notify_visibility(app, false);
    }
}

/// 可见性切换 → (事件内节流子键, 标题, 正文)；状态未变化（重复 show / blur 重入）返回 None。
fn toggle_copy(
    was_visible: bool,
    now_visible: bool,
) -> Option<(&'static str, &'static str, &'static str)> {
    match (was_visible, now_visible) {
        (false, true) => Some(("show", "面板展开", "已展开面板")),
        (true, false) => Some(("hide", "面板收起", "已收起面板")),
        _ => None,
    }
}

/// 只在可见性真正切换时投递 `panelToggle`（默认关闭）：偏好合并 / 计划 / 节流复用通知层。
fn notify_visibility(app: &AppHandle, visible: bool) {
    let was_visible = PANEL_VISIBLE.swap(visible, Ordering::SeqCst);
    if let Some((key, title, body)) = toggle_copy(was_visible, visible) {
        let _ = crate::notify::deliver::deliver_event(
            app,
            yilan_core::settings2::notify::NotificationEvent::PanelToggle,
            key,
            title,
            body,
        );
    }
}

/// 本次打开是否落在剪贴板页：显式 `tab` 优先，没有则看窗口当前 URL 的页签。
/// 面板内点击切页不写 URL（现状），所以「其它页恢复默认高度」以 URL 为准。
fn is_clipboard_tab(tab: Option<&str>, current: &str) -> bool {
    match tab {
        Some(tab) => tab == "clipboard",
        None => current == "clipboard",
    }
}

fn current_tab(window: &tauri::WebviewWindow) -> String {
    window
        .url()
        .ok()
        .and_then(|url| {
            url.query_pairs()
                .find(|(key, _)| key == "tab")
                .map(|(_, value)| value.into_owned())
        })
        .unwrap_or_default()
}

/// 本次打开的面板高度（逻辑 pt）：只有剪贴板页消费 `clipboard.panelHeight*`；其它页恢复 PANEL_HEIGHT。
fn page_height(clipboard: &ClipboardSettings, clipboard_page: bool) -> f64 {
    if clipboard_page {
        effective_panel_height(clipboard) as f64
    } else {
        PANEL_HEIGHT
    }
}

/// 读设置 → 设尺寸 → 按 `panelPosition` 选屏 → 既有锚点公式 → 夹进目标屏 → 设位置。
fn apply_geometry(
    app: &AppHandle,
    window: &tauri::WebviewWindow,
    anchor: Anchor<'_>,
    clipboard_page: bool,
) {
    let settings = crate::settings::SettingsStore::new().current();
    let clipboard = settings.clipboard;
    let last_position = settings.panel.last_position;
    let height = page_height(&clipboard, clipboard_page);
    let _ = window.set_size(LogicalSize::new(PANEL_WIDTH, height));

    let monitors = app.available_monitors().unwrap_or_default();
    let rects: Vec<PanelMonitor> = monitors.iter().map(monitor_rect).collect();
    if rects.is_empty() {
        return;
    }

    let current_scale = window.scale_factor().unwrap_or(1.0);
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

    let tray_physical = match anchor {
        Anchor::Tray(rect) => Some(rect_physical(rect, current_scale)),
        _ => None,
    };
    let tray_index = tray_physical.and_then(|(x, y, width, height)| {
        monitor_index_at(&rects, x + width / 2.0, y + height / 2.0)
    });

    let fallback = tray_index.or(cursor_index);
    let window_index = window.outer_position().ok().and_then(|position| {
        let size = window.outer_size().ok()?;
        monitor_index_at(
            &rects,
            position.x as f64 + size.width as f64 / 2.0,
            position.y as f64 + size.height as f64 / 2.0,
        )
    });
    let last_position_mode = clipboard.panel_position == "lastPosition";
    let picked = if last_position_mode {
        // 上次所在屏优先（仍存在），其次鼠标屏 → 主屏 → 托盘所在屏 → 0。
        pick_last_position_monitor(
            window_index,
            cursor_index,
            main_index,
            tray_index,
            monitors.len(),
        )
    } else {
        pick_panel_monitor(
            &clipboard.panel_position,
            cursor_index,
            main_index,
            active_index,
            fallback,
            monitors.len(),
        )
    };
    let Some(index) = picked else {
        return;
    };
    let screen = rects[index];
    let scale = monitors[index].scale_factor();
    if !scale.is_finite() || scale <= 0.0 {
        return;
    }
    let panel_w = PANEL_WIDTH * scale;
    let panel_h = height * scale;

    let origin = if last_position_mode {
        // 保存的是面板中心相对所在屏的比例；还原后由 panel_origin_from_ratio 夹进屏内。
        let (nx, ny) = parse_panel_position(&last_position).unwrap_or((0.5, 0.5));
        panel_origin_from_ratio(nx, ny, panel_w, panel_h, screen)
    } else {
        match anchor {
            Anchor::Keep => return,
            Anchor::Tray(_) => {
                let Some((rx, ry, rw, rh)) = tray_physical else {
                    return;
                };
                (rx + rw / 2.0 - panel_w / 2.0, ry + rh + TRAY_GAP)
            }
            Anchor::Bottom => (
                screen.x + (screen.width - panel_w) / 2.0,
                screen.y + screen.height - panel_h - BOTTOM_GAP,
            ),
        }
    };
    let (x, y) = clamp_panel_origin(origin.0, origin.1, panel_w, panel_h, screen);
    let _ = window.set_position(PhysicalPosition::new(x, y));
}

/// 拖动面板（M16.4 · G13）：开始原生拖动，`start_dragging` 返回即拖动结束；
/// 随后把面板中心相对所在屏的比例写入 `panel.lastPosition` 并广播设置变更。
/// 程序化 `set_position`（打开面板时的摆位）不经过这里，不会污染 lastPosition。
#[tauri::command]
pub fn panel_start_drag(
    window: tauri::WebviewWindow,
    app: AppHandle,
    store: State<'_, Arc<crate::settings::SettingsStore>>,
) -> bool {
    if window.start_dragging().is_err() {
        return false;
    }
    if !remember_position(&window, &store) {
        return false;
    }
    if let Err(err) = app.emit(
        crate::settings::commands::SETTINGS_CHANGED_EVENT,
        vec!["panel".to_string()],
    ) {
        eprintln!("yilan: 广播设置变更失败 {err}");
    }
    true
}

/// 拖动结束：读窗口位置 / 尺寸与所在屏，归一化写入 `panel.lastPosition`。
fn remember_position(
    window: &tauri::WebviewWindow,
    store: &crate::settings::SettingsStore,
) -> bool {
    let (Ok(position), Ok(size)) = (window.outer_position(), window.outer_size()) else {
        return false;
    };
    let center = (
        position.x as f64 + size.width as f64 / 2.0,
        position.y as f64 + size.height as f64 / 2.0,
    );
    let Some(screen) = window
        .available_monitors()
        .unwrap_or_default()
        .iter()
        .map(monitor_rect)
        .find(|screen| screen.contains(center.0, center.1))
    else {
        return false;
    };
    let (nx, ny) = normalize_panel_position(
        position.x as f64,
        position.y as f64,
        size.width as f64,
        size.height as f64,
        screen,
    );
    let patch = serde_json::json!({ "panel": { "lastPosition": format_panel_position(nx, ny) } });
    match store.patch(&patch) {
        Ok(_) => true,
        Err(err) => {
            eprintln!("yilan: 保存面板最后位置失败 {err}");
            false
        }
    }
}

fn monitor_rect(monitor: &tauri::Monitor) -> PanelMonitor {
    PanelMonitor {
        x: monitor.position().x as f64,
        y: monitor.position().y as f64,
        width: monitor.size().width as f64,
        height: monitor.size().height as f64,
    }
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

/// CG 点坐标 → 屏幕索引：把每块屏的物理矩形按自身 scale 折成点坐标再判定。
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

/// 把页签写进当前 URL 的 query：已在该页就不重启 webview，避免无谓闪烁。
fn navigate_tab(window: &tauri::WebviewWindow, tab: &str) {
    let Ok(mut url) = window.url() else {
        return;
    };
    if url
        .query_pairs()
        .any(|(key, value)| key == "tab" && value == tab)
    {
        return;
    }
    url.set_query(Some(&format!("tab={tab}")));
    if let Err(err) = window.navigate(url) {
        eprintln!("yilan: 面板切页签失败 {err}");
    }
}

/// tray 事件里的 rect 可能是物理或逻辑坐标，统一换算到物理像素。
fn rect_physical(rect: &tauri::Rect, scale: f64) -> (f64, f64, f64, f64) {
    use tauri::{Position, Size};
    let (x, y) = match rect.position {
        Position::Physical(p) => (p.x as f64, p.y as f64),
        Position::Logical(l) => (l.x * scale, l.y * scale),
    };
    let (w, h) = match rect.size {
        Size::Physical(s) => (s.width as f64, s.height as f64),
        Size::Logical(l) => (l.width * scale, l.height * scale),
    };
    (x, y, w, h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipboard_height_applies_only_to_clipboard_page() {
        let mut settings = ClipboardSettings::default();
        assert_eq!(page_height(&settings, false), PANEL_HEIGHT);
        assert_eq!(page_height(&settings, true), 620.0);
        settings.panel_height_layout = "compact".into();
        assert_eq!(page_height(&settings, true), 520.0);
        assert_eq!(page_height(&settings, false), PANEL_HEIGHT);
        settings.panel_height_layout = "tall".into();
        settings.panel_height = 800;
        assert_eq!(page_height(&settings, true), 900.0);
        settings.panel_height = 200;
        settings.panel_height_layout = "standard".into();
        assert_eq!(page_height(&settings, true), 420.0);
    }

    #[test]
    fn clipboard_tab_resolution_prefers_explicit_target() {
        assert!(is_clipboard_tab(Some("clipboard"), "network"));
        assert!(!is_clipboard_tab(Some("network"), "clipboard"));
        assert!(is_clipboard_tab(None, "clipboard"));
        assert!(!is_clipboard_tab(None, "network"));
        assert!(!is_clipboard_tab(None, ""));
    }

    #[test]
    fn toggle_copy_maps_only_real_visibility_changes() {
        assert_eq!(
            toggle_copy(false, true),
            Some(("show", "面板展开", "已展开面板"))
        );
        assert_eq!(
            toggle_copy(true, false),
            Some(("hide", "面板收起", "已收起面板"))
        );
        assert_eq!(
            toggle_copy(false, false),
            None,
            "重复 hide / blur 重入不重复投递"
        );
        assert_eq!(toggle_copy(true, true), None, "重复 show 不重复投递");
    }

    #[test]
    fn rect_physical_converts_logical_by_scale() {
        use tauri::{LogicalPosition, LogicalSize, PhysicalPosition, PhysicalSize, Position, Size};
        let logical = tauri::Rect {
            position: Position::Logical(LogicalPosition::new(10.0, 20.0)),
            size: Size::Logical(LogicalSize::new(30.0, 40.0)),
        };
        assert_eq!(rect_physical(&logical, 2.0), (20.0, 40.0, 60.0, 80.0));
        let physical = tauri::Rect {
            position: Position::Physical(PhysicalPosition::new(10, 20)),
            size: Size::Physical(PhysicalSize::new(30, 40)),
        };
        assert_eq!(rect_physical(&physical, 2.0), (10.0, 20.0, 30.0, 40.0));
    }
}
