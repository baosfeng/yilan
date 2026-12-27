//! macOS 应用菜单（D3）：一览 / 文件 / 编辑 / 视图 / 窗口 / 帮助。
//!
//! 自定义项 id 与托盘共用 `crate::tray`（settings / shortcuts / snip-* / clipboard /
//! pin-manager / snip-history / panel-* / quit），标准项用 `PredefinedMenuItem`
//! 保证 WebView 文本编辑可用。仅 macOS 注册（见 lib.rs 的 cfg），其它平台不装菜单栏。

use std::sync::Arc;

use tauri::menu::{AboutMetadata, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Manager};
use yilan_core::snip::hotkey::SnipAction;

use crate::settings::SettingsStore;
use crate::tray;

/// 应用菜单专属项：关闭当前 key window（⌘W）。
const MENU_CLOSE_WINDOW: &str = "close-window";
/// 帮助菜单里的「快捷键速查」用独立 id，分发到与视图菜单同一动作。
const MENU_SHORTCUTS_HELP: &str = "shortcuts-help";

fn about_metadata(app: &AppHandle) -> AboutMetadata<'static> {
    let version = app.package_info().version.to_string();
    AboutMetadata {
        name: Some("一览".into()),
        version: Some(version.clone()),
        short_version: Some(version),
        copyright: Some("© 一览 Yilan".into()),
        ..Default::default()
    }
}

/// 文件 → 区域截图：文案带当前热键（与托盘同一份格式化，设置变更后经 refresh 重建）。
fn region_label(app: &AppHandle) -> String {
    let hotkeys = app
        .try_state::<Arc<SettingsStore>>()
        .map(|store| store.current().snip.hotkey)
        .unwrap_or_default();
    tray::menu_text(
        "区域截图",
        Some(tray::snip_shortcut(SnipAction::Region, &hotkeys)),
    )
}

pub fn build(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let metadata = about_metadata(app);
    let app_menu = Submenu::with_items(
        app,
        "一览",
        true,
        &[
            &PredefinedMenuItem::about(app, Some("关于一览"), Some(metadata.clone()))?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, tray::MENU_SETTINGS, "设置…", true, Some("Cmd+,"))?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::services(app, Some("服务"))?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::hide(app, Some("隐藏一览"))?,
            &PredefinedMenuItem::hide_others(app, Some("隐藏其他"))?,
            &PredefinedMenuItem::show_all(app, Some("全部显示"))?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, tray::MENU_QUIT, "退出一览", true, Some("Cmd+Q"))?,
        ],
    )?;
    let file_menu = Submenu::with_items(
        app,
        "文件",
        true,
        &[
            &MenuItem::with_id(app, MENU_CLOSE_WINDOW, "关闭窗口", true, Some("Cmd+W"))?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(
                app,
                tray::MENU_SNIP_REGION,
                region_label(app),
                true,
                None::<&str>,
            )?,
            &MenuItem::with_id(app, tray::MENU_SETTINGS, "设置…", true, None::<&str>)?,
        ],
    )?;
    let edit_menu = Submenu::with_items(
        app,
        "编辑",
        true,
        &[
            &PredefinedMenuItem::undo(app, Some("撤销"))?,
            &PredefinedMenuItem::redo(app, Some("重做"))?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::cut(app, Some("剪切"))?,
            &PredefinedMenuItem::copy(app, Some("拷贝"))?,
            &PredefinedMenuItem::paste(app, Some("粘贴"))?,
            &PredefinedMenuItem::select_all(app, Some("全选"))?,
        ],
    )?;
    let view_menu = Submenu::with_items(
        app,
        "视图",
        true,
        &[
            &MenuItem::with_id(app, tray::MENU_SHORTCUTS, "快捷键速查", true, Some("Cmd+/"))?,
            &PredefinedMenuItem::fullscreen(app, Some("全屏"))?,
        ],
    )?;
    let window_menu = Submenu::with_items(
        app,
        "窗口",
        true,
        &[
            &PredefinedMenuItem::minimize(app, Some("最小化"))?,
            &PredefinedMenuItem::maximize(app, Some("缩放"))?,
        ],
    )?;
    let help_menu = Submenu::with_items(
        app,
        "帮助",
        true,
        &[
            &MenuItem::with_id(app, MENU_SHORTCUTS_HELP, "快捷键速查", true, None::<&str>)?,
            &PredefinedMenuItem::about(app, Some("关于一览"), Some(metadata))?,
        ],
    )?;
    Menu::with_items(
        app,
        &[
            &app_menu,
            &file_menu,
            &edit_menu,
            &view_menu,
            &window_menu,
            &help_menu,
        ],
    )
}

/// 菜单事件分发：关闭窗口与帮助里的速查为本模块专属 id，其余交给托盘共用分发。
pub fn on_event(app: &AppHandle, event: MenuEvent) {
    let id = event.id().as_ref();
    match id {
        MENU_CLOSE_WINDOW => close_key_window(app),
        MENU_SHORTCUTS_HELP => tray::open_shortcuts(app),
        _ => {
            tray::handle_menu_id(app, id);
        }
    }
}

/// 设置变更后重建应用菜单（文件 → 区域截图的键位文案跟随设置）。
pub(crate) fn refresh(app: &AppHandle) {
    match build(app) {
        Ok(menu) => {
            if let Err(error) = app.set_menu(menu) {
                eprintln!("yilan: 重建应用菜单失败：{error}");
            }
        }
        Err(error) => eprintln!("yilan: 构建应用菜单失败：{error}"),
    }
}

/// ⌘W：关闭当前 key window（设置窗 close / 主面板 hide / 剪贴板弹窗收起）。
fn close_key_window(app: &AppHandle) {
    let windows = app.webview_windows();
    if let Some(window) = windows
        .values()
        .find(|window| window.is_focused().unwrap_or(false))
    {
        close_window(app, window);
        return;
    }
    // 没有聚焦窗口时保守处理：设置窗可见就关，主面板可见则收起。
    if let Some(window) = app.get_webview_window(crate::settings::window::SETTINGS_LABEL) {
        if window.is_visible().unwrap_or(false) {
            let _ = window.close();
            return;
        }
    }
    if let Some(window) = app.get_webview_window(crate::panel::PANEL_LABEL) {
        if window.is_visible().unwrap_or(false) {
            crate::panel::hide(app);
        }
    }
}

fn close_window(app: &AppHandle, window: &tauri::WebviewWindow) {
    match window.label() {
        crate::settings::window::SETTINGS_LABEL => {
            let _ = window.close();
        }
        crate::panel::PANEL_LABEL => crate::panel::hide(app),
        crate::clipboard::popup::POPUP_LABEL => crate::clipboard::popup::hide(app),
        _ => {
            let _ = window.close();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_ids_are_shared_with_tray_or_local() {
        // 与托盘共用的 id 由 tray 解析；本模块专属 id 不走托盘分发。
        for id in [
            tray::MENU_SETTINGS,
            tray::MENU_QUIT,
            tray::MENU_SNIP_REGION,
            tray::MENU_SHORTCUTS,
            tray::MENU_CLIPBOARD,
            tray::MENU_PIN_MANAGER,
            tray::MENU_SNIP_HISTORY,
            tray::MENU_PANEL_SYSTEM,
        ] {
            assert!(tray::MenuAction::parse(id).is_some(), "托盘应能分发：{id}");
        }
        assert!(tray::MenuAction::parse(MENU_CLOSE_WINDOW).is_none());
        assert!(tray::MenuAction::parse(MENU_SHORTCUTS_HELP).is_none());
    }
}
