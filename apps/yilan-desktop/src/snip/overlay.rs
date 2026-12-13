//! 截图覆盖层窗口：每块屏一个 Tauri 透明 WebviewWindow，绘制与交互全在 ui 侧。
//!
//! 为什么不是原生 NSPanel：真机实测原生 view 的 drawRect 上不了屏、mouseDown 不触发
//! （见 `docs/14-M6契约.md` 文末变更）。窗口口径：transparent / decorations:false /
//! always_on_top / skip_taskbar / shadow:false / visible_on_all_workspaces，
//! 位置与尺寸 = 该屏**逻辑点** frame（Tauri 逻辑坐标即 CG 左上原点口径，实测一致）。
//!
//! 窗口 URL 携带会话参数：`index.html?overlay=<sessionId>&display=<id>&scale=<scale>`。

use tauri::window::Color;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

use yilan_platform::snip::DisplayInfo;

/// 覆盖层窗口标签前缀，多屏按 display id 区分。
pub const LABEL_PREFIX: &str = "snip-overlay-";

pub fn label(display_id: u32) -> String {
    format!("{LABEL_PREFIX}{display_id}")
}

/// 每块屏建一个覆盖层；返回成功创建的窗口数。任何一块失败都不影响其它屏。
pub fn present(
    app: &AppHandle,
    session_id: &str,
    displays: &[DisplayInfo],
) -> Result<usize, String> {
    close_all(app);
    let mut built = 0;
    for (index, display) in displays.iter().enumerate() {
        match build(app, session_id, display, index == 0) {
            Ok(()) => built += 1,
            Err(error) => eprintln!("yilan: 覆盖层窗口创建失败（屏 {}）：{error}", display.id),
        }
    }
    if built == 0 {
        return Err("没有可用的覆盖层窗口".to_string());
    }
    Ok(built)
}

fn build(
    app: &AppHandle,
    session_id: &str,
    display: &DisplayInfo,
    autotest: bool,
) -> tauri::Result<()> {
    let scale = display.scale();
    let mut url = format!(
        "index.html?overlay={session_id}&display={}&scale={scale}",
        display.id
    );
    // 开发/自检逃生口：YILAN_SNIP_AUTOTEST 让第一块屏的覆盖层自己跑一遍演示（不抢键盘）。
    if autotest && std::env::var("YILAN_SNIP_AUTOTEST").is_ok() {
        url.push_str("&autotest=1");
    }
    let window = WebviewWindowBuilder::new(app, label(display.id), WebviewUrl::App(url.into()))
        .title("一览截图")
        .position(display.frame.x, display.frame.y)
        .inner_size(display.frame.w, display.frame.h)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible_on_all_workspaces(true)
        .resizable(false)
        .background_color(Color(0, 0, 0, 0))
        .visible(false)
        .focused(true)
        .build()?;
    // 先建后显示：少一帧白底（webview 首帧要等前端挂载，窗口本身透明）。
    window.show()?;
    window.set_focus()?;
    Ok(())
}

/// 关闭全部覆盖层（任一窗口确认或取消都走这里）。
pub fn close_all(app: &AppHandle) {
    for (label, window) in app.webview_windows() {
        if label.starts_with(LABEL_PREFIX) {
            let _ = window.close();
        }
    }
}
