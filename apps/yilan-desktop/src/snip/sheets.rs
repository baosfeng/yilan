//! 截图历史 / 贴图管理屏幕浮层窗口（M21）：Tauri 透明无边框窗口，复用同一份前端包。
//!
//! URL：`index.html?overlay=history-gallery|pin-manager&display=0&scale=1`；
//! 前端由 Overlay.svelte 按 sessionId 分支渲染 HistoryGallery / PinManager。

use tauri::window::Color;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

/// 截图历史浮层窗口标签。
pub const HISTORY_LABEL: &str = "snip-sheet-history";
/// 贴图管理浮层窗口标签。
pub const PIN_LABEL: &str = "snip-sheet-pin-manager";

/// kind →（窗口 label、标题、逻辑尺寸）；兼容历史/贴图别名。
fn spec(kind: &str) -> Result<(&'static str, &'static str, f64, f64), String> {
    match kind {
        "history" | "history-gallery" => Ok((HISTORY_LABEL, "截图历史", 1140.0, 660.0)),
        "pin-manager" | "pins" => Ok((PIN_LABEL, "贴图管理", 760.0, 560.0)),
        _ => Err(format!("未知的截图浮层：{kind}")),
    }
}

/// 打开或聚焦浮层窗口；已存在时只显示并聚焦。
pub fn open(app: &AppHandle, kind: &str) -> Result<(), String> {
    let (label, title, width, height) = spec(kind)?;
    if let Some(window) = app.get_webview_window(label) {
        window
            .show()
            .map_err(|error| format!("{title}窗口显示失败：{error}"))?;
        let _ = window.set_focus();
        crate::window_focus::focus_webview(&window);
        return Ok(());
    }
    let overlay = if label == PIN_LABEL {
        "pin-manager"
    } else {
        "history-gallery"
    };
    let url = format!("index.html?overlay={overlay}&display=0&scale=1");
    let window = WebviewWindowBuilder::new(app, label, WebviewUrl::App(url.into()))
        .title(title)
        .inner_size(width, height)
        .min_inner_size(640.0, 420.0)
        .decorations(false)
        .transparent(true)
        .shadow(true)
        .always_on_top(true)
        .resizable(false)
        .background_color(Color(0, 0, 0, 0))
        .visible(false)
        .focused(true)
        .build()
        .map_err(|error| format!("{title}窗口创建失败：{error}"))?;
    window
        .show()
        .map_err(|error| format!("{title}窗口显示失败：{error}"))?;
    let _ = window.set_focus();
    crate::window_focus::focus_webview(&window);
    Ok(())
}

/// 关闭浮层窗口（前端关闭按钮 / Esc 共用）。
pub fn close(app: &AppHandle, kind: &str) -> bool {
    let Ok((label, ..)) = spec(kind) else {
        return false;
    };
    match app.get_webview_window(label) {
        Some(window) => window.close().is_ok(),
        None => false,
    }
}

#[tauri::command]
pub fn snip_sheet_open(app: AppHandle, kind: String) -> Result<(), String> {
    open(&app, &kind)
}

#[tauri::command]
pub fn snip_sheet_close(app: AppHandle, kind: String) -> bool {
    close(&app, &kind)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_map_to_labels_and_sizes() {
        let (label, _, width, height) = spec("history").expect("history");
        assert_eq!(label, HISTORY_LABEL);
        assert!(width > height);
        let (label, _, width, height) = spec("pin-manager").expect("pin");
        assert_eq!(label, PIN_LABEL);
        assert!(width < 800.0 && height < 600.0);
        assert_eq!(spec("history-gallery").unwrap().0, HISTORY_LABEL);
        assert_eq!(spec("pins").unwrap().0, PIN_LABEL);
        assert!(spec("settings").is_err());
    }
}
