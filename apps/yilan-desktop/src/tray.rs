use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{App, Manager, PhysicalPosition};

pub const TRAY_ID: &str = "main";

/// 窗口失焦到下一次托盘点击之间的静默期：
/// 先 blur 后 click，若不做窗口判断，点击托盘想把面板收起来会被重新弹开。
static LAST_BLUR_MS: AtomicU64 = AtomicU64::new(0);

pub fn note_focus_lost() {
    LAST_BLUR_MS.store(now_ms(), Ordering::Relaxed);
}

fn recently_blurred() -> bool {
    let last = LAST_BLUR_MS.load(Ordering::Relaxed);
    last != 0 && now_ms().saturating_sub(last) < 250
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn install(app: &App) -> tauri::Result<()> {
    // 菜单栏用专用的模板图标（透明底 + 纯 alpha 形状），
    // 应用图标的实心底会被 template 渲染成一整块白。
    let icon = tauri::image::Image::from_bytes(include_bytes!("../icons/tray@2x.png"))?;

    #[cfg(target_os = "macos")]
    let builder = TrayIconBuilder::with_id(TRAY_ID).icon_templated(icon);
    #[cfg(not(target_os = "macos"))]
    let builder = TrayIconBuilder::with_id(TRAY_ID).icon(icon);

    // 右键菜单：左键仍走「开关面板」，菜单只在右键出现（show_menu_on_left_click(false)），
    // 否则 macOS 上左键会被菜单接管，M1 的托盘交互会失效。
    let settings_item = tauri::menu::MenuItemBuilder::with_id("settings", "设置…").build(app)?;
    let quit_item = tauri::menu::MenuItemBuilder::with_id("quit", "退出").build(app)?;
    let menu = tauri::menu::MenuBuilder::new(app)
        .items(&[&settings_item, &quit_item])
        .build()?;

    builder
        .tooltip("一览")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "settings" => {
                let _ = crate::settings::window::open(app);
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .title("--")
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                rect,
                ..
            } = event
            {
                toggle_panel(tray.app_handle(), rect);
            }
        })
        .build(app)?;

    Ok(())
}

fn toggle_panel(app: &tauri::AppHandle, rect: tauri::Rect) {
    let Some(win) = app.get_webview_window(crate::panel::PANEL_LABEL) else {
        return;
    };

    if win.is_visible().unwrap_or(false) {
        let _ = win.hide();
        return;
    }

    if recently_blurred() {
        return;
    }

    // 面板成为 key window 前记录目标 App（粘贴栈 / 合成粘贴要用）。
    if let Some(state) = app.try_state::<std::sync::Arc<crate::clipboard::ClipboardState>>() {
        state.record_target();
    }

    let scale = win.scale_factor().unwrap_or(1.0);
    let (rx, ry, rw, rh) = rect_physical(&rect, scale);
    let width = win
        .outer_size()
        .map(|s| s.width as f64)
        .unwrap_or(crate::panel::PANEL_WIDTH * scale);
    let x = rx + rw / 2.0 - width / 2.0;
    let y = ry + rh + 6.0;
    let _ = win.set_position(PhysicalPosition::new(x, y));

    let _ = win.show();
    let _ = win.set_focus();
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
