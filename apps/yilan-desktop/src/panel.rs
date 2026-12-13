use tauri::{App, LogicalPosition, WebviewUrl, WebviewWindowBuilder};

pub const PANEL_LABEL: &str = "panel";
pub const PANEL_WIDTH: f64 = 520.0;
pub const PANEL_HEIGHT: f64 = 620.0;

pub fn create(app: &App) -> tauri::Result<()> {
    let win = WebviewWindowBuilder::new(app, PANEL_LABEL, WebviewUrl::App("index.html".into()))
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
