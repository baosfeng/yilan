use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{App, AppHandle, Manager};

pub const TRAY_ID: &str = "main";

/// 右键菜单项 id：菜单构建与事件分发共用这一套常量，改名只改一处。
pub const MENU_SNIP: &str = "snip";
pub const MENU_SNIP_DELAY: &str = "snip-delay";
pub const MENU_SNIP_DELAY_3: &str = "snip-delay-3s";
pub const MENU_SNIP_DELAY_5: &str = "snip-delay-5s";
pub const MENU_SNIP_DELAY_10: &str = "snip-delay-10s";
pub const MENU_SNIP_HISTORY: &str = "snip-history";
pub const MENU_CLIPBOARD: &str = "clipboard";
pub const MENU_SETTINGS: &str = "settings";
pub const MENU_QUIT: &str = "quit";

/// 托盘右键菜单动作（事件 id → 动作）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayAction {
    Snip,
    /// 延时截图：值 = 倒计时毫秒数（3 / 5 / 10 秒）。
    SnipDelay(u64),
    /// 截图历史：打开面板并直达 `?tab=snip`（INT-01）。
    SnipHistory,
    Clipboard,
    Settings,
    Quit,
}

impl TrayAction {
    /// 未知 id 返回 `None`：菜单里以后加分隔符 / 子菜单也不会误触发动作。
    pub fn parse(id: &str) -> Option<Self> {
        match id {
            MENU_SNIP => Some(Self::Snip),
            MENU_SNIP_DELAY_3 => Some(Self::SnipDelay(3_000)),
            MENU_SNIP_DELAY_5 => Some(Self::SnipDelay(5_000)),
            MENU_SNIP_DELAY_10 => Some(Self::SnipDelay(10_000)),
            MENU_SNIP_HISTORY => Some(Self::SnipHistory),
            MENU_CLIPBOARD => Some(Self::Clipboard),
            MENU_SETTINGS => Some(Self::Settings),
            MENU_QUIT => Some(Self::Quit),
            _ => None,
        }
    }
}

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
    // 菜单栏用 18pt 模板图标（透明底 + 纯 alpha 形状，M19 三流归一 glyph）。
    // Tauri 按 1x 像素绘制自选图标；`tray@2x.png` 只作设计源，传 36px 会被系统压到 22pt 变虚。
    let icon = tauri::image::Image::from_bytes(include_bytes!("../icons/tray.png"))?;

    #[cfg(target_os = "macos")]
    let builder = TrayIconBuilder::with_id(TRAY_ID).icon_templated(icon);
    #[cfg(not(target_os = "macos"))]
    let builder = TrayIconBuilder::with_id(TRAY_ID).icon(icon);

    // 右键菜单：左键仍走「开关面板」，菜单只在右键出现（show_menu_on_left_click(false)），
    // 否则 macOS 上左键会被菜单接管，M1 的托盘交互会失效。
    let snip_item = tauri::menu::MenuItemBuilder::with_id(MENU_SNIP, "截图…").build(app)?;
    let delay_3s_item =
        tauri::menu::MenuItemBuilder::with_id(MENU_SNIP_DELAY_3, "3 秒").build(app)?;
    let delay_5s_item =
        tauri::menu::MenuItemBuilder::with_id(MENU_SNIP_DELAY_5, "5 秒").build(app)?;
    let delay_10s_item =
        tauri::menu::MenuItemBuilder::with_id(MENU_SNIP_DELAY_10, "10 秒").build(app)?;
    let delay_menu = tauri::menu::SubmenuBuilder::with_id(app, MENU_SNIP_DELAY, "延时截图")
        .items(&[&delay_3s_item, &delay_5s_item, &delay_10s_item])
        .build()?;
    let snip_history_item =
        tauri::menu::MenuItemBuilder::with_id(MENU_SNIP_HISTORY, "截图历史…").build(app)?;
    let clipboard_item =
        tauri::menu::MenuItemBuilder::with_id(MENU_CLIPBOARD, "剪贴板…").build(app)?;
    let settings_item = tauri::menu::MenuItemBuilder::with_id(MENU_SETTINGS, "设置…").build(app)?;
    let quit_item = tauri::menu::MenuItemBuilder::with_id(MENU_QUIT, "退出").build(app)?;
    let menu = tauri::menu::MenuBuilder::new(app)
        .items(&[
            &snip_item,
            &delay_menu,
            &snip_history_item,
            &clipboard_item,
            &settings_item,
            &quit_item,
        ])
        .build()?;

    builder
        .tooltip("一览")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match TrayAction::parse(event.id().as_ref()) {
            Some(TrayAction::Snip) => start_snip(app),
            Some(TrayAction::SnipDelay(delay_ms)) => start_snip_delay(app, delay_ms),
            Some(TrayAction::SnipHistory) => open_snip_history_panel(app),
            Some(TrayAction::Clipboard) => open_clipboard_panel(app),
            Some(TrayAction::Settings) => {
                let _ = crate::settings::window::open(app);
            }
            Some(TrayAction::Quit) => app.exit(0),
            None => {}
        })
        .title("")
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

/// 「截图…」：复用 ⌃⇧S 的同一条启动入口（未授权时由它开系统设置深链，行为不改）。
fn start_snip(app: &AppHandle) {
    let Some(state) = app.try_state::<Arc<crate::snip::SnipState>>() else {
        return;
    };
    let state = Arc::clone(state.inner());
    crate::snip::hotkey::start(&state);
}

/// 「截图历史…」：打开屏幕级「截图历史」浮层窗口（M21 原型 15-history-gallery）。
fn open_snip_history_panel(app: &AppHandle) {
    if let Err(error) = crate::snip::sheets::open(app, "history") {
        eprintln!("yilan: 打开截图历史浮层失败：{error}");
    }
}

/// 「剪贴板…」：唤起独立的剪贴板底部弹出条窗口（不再是主面板页签）。
fn open_clipboard_panel(app: &AppHandle) {
    if let Some(state) = app.try_state::<Arc<crate::clipboard::ClipboardState>>() {
        crate::clipboard::popup::show(app, state.inner());
    }
}

/// 「延时截图」子菜单：复用热键的权限检查与延时启动入口（后端延时分支会先收起面板）。
fn start_snip_delay(app: &AppHandle, delay_ms: u64) {
    let Some(state) = app.try_state::<Arc<crate::snip::SnipState>>() else {
        return;
    };
    let state = Arc::clone(state.inner());
    crate::snip::hotkey::start_delay(&state, delay_ms);
}

fn toggle_panel(app: &AppHandle, rect: tauri::Rect) {
    let Some(win) = app.get_webview_window(crate::panel::PANEL_LABEL) else {
        return;
    };

    if win.is_visible().unwrap_or(false) {
        crate::panel::hide(app);
        return;
    }

    if recently_blurred() {
        return;
    }

    crate::panel::show(app, Some(rect), None);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_ids_map_to_actions() {
        assert_eq!(TrayAction::parse(MENU_SNIP), Some(TrayAction::Snip));
        assert_eq!(
            TrayAction::parse(MENU_SNIP_DELAY_3),
            Some(TrayAction::SnipDelay(3_000))
        );
        assert_eq!(
            TrayAction::parse(MENU_SNIP_DELAY_5),
            Some(TrayAction::SnipDelay(5_000))
        );
        assert_eq!(
            TrayAction::parse(MENU_SNIP_DELAY_10),
            Some(TrayAction::SnipDelay(10_000))
        );
        assert_eq!(
            TrayAction::parse(MENU_SNIP_HISTORY),
            Some(TrayAction::SnipHistory)
        );
        assert_eq!(
            TrayAction::parse(MENU_CLIPBOARD),
            Some(TrayAction::Clipboard)
        );
        assert_eq!(TrayAction::parse(MENU_SETTINGS), Some(TrayAction::Settings));
        assert_eq!(TrayAction::parse(MENU_QUIT), Some(TrayAction::Quit));
    }

    #[test]
    fn unknown_menu_id_is_ignored() {
        // 菜单里以后加分隔符 / 子菜单：未知 id 不能触发任何动作。
        assert_eq!(TrayAction::parse(""), None);
        assert_eq!(TrayAction::parse("transfer"), None);
        assert_eq!(TrayAction::parse("Snip"), None);
        // 子菜单容器本身不触发动作，只有三个延时档位是可执行项。
        assert_eq!(TrayAction::parse(MENU_SNIP_DELAY), None);
        assert_eq!(TrayAction::parse("snip-delay-7s"), None);
    }
}
