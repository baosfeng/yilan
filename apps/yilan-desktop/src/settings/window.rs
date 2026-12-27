//! 设置窗口：独立窗口（不是菜单面板），760×540 可缩放。
//!
//! 前端按 `?window=settings` 渲染设置界面；窗口只创建一次，再次打开复用并置前。

use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

pub const SETTINGS_LABEL: &str = "settings";
pub const WIDTH: f64 = 760.0;
pub const HEIGHT: f64 = 540.0;
pub const MIN_WIDTH: f64 = 680.0;
pub const MIN_HEIGHT: f64 = 480.0;

/// 设置窗口首屏 URL。`tab` 只来自开发 / 截图用的 `YILAN_OPEN_SETTINGS_TAB`，
/// 运行时正常入口不带 tab（由侧栏切换 / 记忆）；白名单字符防止拼出意外 query。
fn settings_url_for(tab: Option<&str>) -> String {
    match tab.filter(|value| {
        !value.is_empty()
            && value
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
    }) {
        Some(value) => format!("index.html?window=settings&tab={value}"),
        None => "index.html?window=settings".to_string(),
    }
}

/// 打开（或前置）设置窗口；已存在时不重复创建。
pub fn open(app: &AppHandle) -> Result<(), String> {
    crate::window_effects::sync_theme(app);
    if let Some(win) = app.get_webview_window(SETTINGS_LABEL) {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
        let webview: &tauri::Webview = win.as_ref();
        let _ = webview.set_focus();
        return Ok(());
    }
    let initial_tab = std::env::var("YILAN_OPEN_SETTINGS_TAB").ok();
    #[cfg_attr(not(target_os = "macos"), allow(unused_mut))]
    let mut builder = WebviewWindowBuilder::new(
        app,
        SETTINGS_LABEL,
        WebviewUrl::App(settings_url_for(initial_tab.as_deref()).into()),
    )
    .title("设置")
    .inner_size(WIDTH, HEIGHT)
    .min_inner_size(MIN_WIDTH, MIN_HEIGHT)
    .resizable(true)
    // 先隐藏再铺材质，避免首帧白底闪一下。
    .visible(false);

    // macOS 原生设置窗口观感：保留红黄绿，标题栏叠进内容并隐藏标题文字；
    // 窗口透明后整窗毛玻璃才能透出（tauri.conf.json 已开 macOSPrivateApi）。
    #[cfg(target_os = "macos")]
    {
        builder = builder
            .title_bar_style(tauri::TitleBarStyle::Overlay)
            .hidden_title(true)
            .transparent(true);
    }

    let win = builder
        .build()
        .map_err(|error| format!("设置窗口创建失败：{error}"))?;
    crate::window_effects::apply_settings_material(&win);
    let _ = win.show();
    let _ = win.set_focus();
    let webview: &tauri::Webview = win.as_ref();
    let _ = webview.set_focus();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::settings_url_for;

    #[test]
    fn settings_url_accepts_only_plain_tab_ids() {
        assert_eq!(settings_url_for(None), "index.html?window=settings");
        assert_eq!(
            settings_url_for(Some("permissions")),
            "index.html?window=settings&tab=permissions"
        );
        assert_eq!(settings_url_for(Some("")), "index.html?window=settings");
        assert_eq!(
            settings_url_for(Some("permissions&x=1")),
            "index.html?window=settings"
        );
    }
}
