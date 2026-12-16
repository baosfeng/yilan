use std::sync::Arc;

use tauri::{
    App, AppHandle, LogicalPosition, Manager, PhysicalPosition, WebviewUrl, WebviewWindowBuilder,
};

pub const PANEL_LABEL: &str = "panel";
pub const PANEL_WIDTH: f64 = 520.0;
pub const PANEL_HEIGHT: f64 = 620.0;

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

/// 从托盘菜单 / 热键打开面板：记目标 App → 摆到托盘图标下方 →（可选）切页签 → 上屏聚焦。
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
    if let Some(rect) = rect.as_ref() {
        position_under_tray(&window, rect);
    }

    if let Some(tab) = tab {
        navigate_tab(&window, tab);
    }

    let _ = window.show();
    let _ = window.set_focus();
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

/// 面板贴在托盘图标正下方、水平居中。
fn position_under_tray(window: &tauri::WebviewWindow, rect: &tauri::Rect) {
    let scale = window.scale_factor().unwrap_or(1.0);
    let (rx, ry, rw, rh) = rect_physical(rect, scale);
    let width = window
        .outer_size()
        .map(|size| size.width as f64)
        .unwrap_or(PANEL_WIDTH * scale);
    let x = rx + rw / 2.0 - width / 2.0;
    let y = ry + rh + 6.0;
    let _ = window.set_position(PhysicalPosition::new(x, y));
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
