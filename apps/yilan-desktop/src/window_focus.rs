//! 窗口取键统一入口（macOS 真机经验）：只 set_focus 窗口不够，
//! 必须把 WKWebView 设为第一响应者，否则窗口可见但 Esc / 快捷键 / 点击进不了前端。
//! 所有 WebviewWindow 显示/聚焦都走这里，避免再次出现「窗口在屏上但键盘无反应」。

use tauri::WebviewWindow;

/// 把窗口的 WKWebView 设为第一响应者。
pub(crate) fn focus_webview(window: &WebviewWindow) {
    let webview: &tauri::Webview = window.as_ref();
    let _ = webview.set_focus();
}

/// 显示并取键（已有窗口复用）。
pub(crate) fn show_and_focus(window: &WebviewWindow) {
    let _ = window.show();
    let _ = window.set_focus();
    focus_webview(window);
}
