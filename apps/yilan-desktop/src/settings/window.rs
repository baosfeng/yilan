//! 设置窗口：独立窗口（不是菜单面板），760×540 可缩放。
//!
//! 前端按 `?window=settings` 渲染设置界面；窗口只创建一次，再次打开复用并置前。

use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

pub const SETTINGS_LABEL: &str = "settings";
pub const WIDTH: f64 = 760.0;
pub const HEIGHT: f64 = 540.0;
pub const MIN_WIDTH: f64 = 680.0;
pub const MIN_HEIGHT: f64 = 480.0;

/// 打开（或前置）设置窗口；已存在时不重复创建。
pub fn open(app: &AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window(SETTINGS_LABEL) {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
        return Ok(());
    }
    WebviewWindowBuilder::new(
        app,
        SETTINGS_LABEL,
        WebviewUrl::App("index.html?window=settings".into()),
    )
    .title("设置")
    .inner_size(WIDTH, HEIGHT)
    .min_inner_size(MIN_WIDTH, MIN_HEIGHT)
    .resizable(true)
    .build()
    .map(|_| ())
    .map_err(|error| format!("设置窗口创建失败：{error}"))
}
