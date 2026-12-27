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
/// 倒计时 HUD 用独立前缀：到点重建覆盖层时不会和旧标签撞车。
pub const COUNTDOWN_PREFIX: &str = "snip-countdown-";

/// 把原生窗口抬到屏幕保护程序层级（NSScreenSaverWindowLevel=1000），高于菜单栏（24/25）
/// 与系统展开的菜单（101）。必须在主线程调用；拿不到 NSWindow 只记日志，不阻断上屏。
#[cfg(target_os = "macos")]
fn raise_window_level(window: &tauri::WebviewWindow, label: &str) {
    use objc2_app_kit::{NSScreenSaverWindowLevel, NSWindow, NSWindowCollectionBehavior};
    let pointer = match window.ns_window() {
        Ok(pointer) => pointer.cast::<NSWindow>(),
        Err(error) => {
            eprintln!("yilan: 窗口层级设置失败（{label} 拿不到 NSWindow）：{error}");
            return;
        }
    };
    // SAFETY: `ns_window` 返回该 Tauri 窗口存活的原生 NSWindow；本函数只在主线程执行，
    // 且只调用 setLevel / setCollectionBehavior。
    unsafe {
        let native = &*pointer;
        native.setLevel(NSScreenSaverWindowLevel);
        native.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::Stationary,
        );
    }
}

/// 在主线程里先设原生层级再 `show`（show 之前生效，避免首帧被菜单栏压住）。
/// 层级设置失败只记日志；显示 / 聚焦失败原样返回给调用方记录。
fn reveal(
    app: &AppHandle,
    window: &tauri::WebviewWindow,
    label: &str,
    focus: bool,
) -> Result<(), String> {
    let window = window.clone();
    let label = label.to_string();
    let thread_label = label.clone();
    let (sender, receiver) = std::sync::mpsc::sync_channel::<Result<(), String>>(1);
    app.run_on_main_thread(move || {
        #[cfg(target_os = "macos")]
        raise_window_level(&window, &thread_label);
        let outcome = window
            .show()
            .map_err(|error| format!("窗口显示失败（{thread_label}）：{error}"));
        let outcome = outcome.and_then(|()| {
            if focus {
                window
                    .set_focus()
                    .map_err(|error| format!("窗口聚焦失败（{thread_label}）：{error}"))?;
                // 窗口成为 key 还不够：必须把 WKWebView 设为第一响应者，否则键盘事件进不了前端（Esc / 快捷键失效）。
                let webview: &tauri::Webview = window.as_ref();
                webview
                    .set_focus()
                    .map_err(|error| format!("覆盖层 webview 聚焦失败（{thread_label}）：{error}"))
            } else {
                Ok(())
            }
        });
        let _ = sender.send(outcome);
    })
    .map_err(|error| format!("主线程派发失败（{label}）：{error}"))?;
    receiver
        .recv()
        .map_err(|_| format!("主线程未返回显示结果（{label}）"))?
}

pub fn label(display_id: u32) -> String {
    format!("{LABEL_PREFIX}{display_id}")
}

/// 每块屏建一个覆盖层；返回成功创建的窗口数。任何一块失败都不影响其它屏。
pub fn present(
    app: &AppHandle,
    session_id: &str,
    displays: &[DisplayInfo],
    mode: &str,
) -> Result<usize, String> {
    close_all(app);
    let mut built = 0;
    for (index, display) in displays.iter().enumerate() {
        match build(app, session_id, display, index == 0, mode) {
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
    mode: &str,
) -> Result<(), String> {
    let scale = display.scale();
    let mut url = format!(
        "index.html?overlay={session_id}&display={}&scale={scale}",
        display.id
    );
    // 热键入口模式：scroll（框选后自动开始滚动截图）/ ocr（框选后自动识别，或 ⌘O 整屏）。
    if !mode.is_empty() {
        url.push_str("&mode=");
        url.push_str(mode);
    }
    // 开发/自检逃生口：YILAN_SNIP_AUTOTEST 让第一块屏的覆盖层自己跑一遍场景。
    // 值 = 1（十标注演示）/ hover / selectall / magnifier / pick；
    // YILAN_SNIP_AUTOTEST_POINT="x,y" 给放大镜与取色场景定点。
    if autotest {
        if let Ok(scenario) = std::env::var("YILAN_SNIP_AUTOTEST") {
            let scenario = scenario.trim().to_ascii_lowercase();
            if scenario.chars().all(|value| value.is_ascii_alphanumeric()) && !scenario.is_empty() {
                url.push_str("&autotest=");
                url.push_str(&scenario);
            }
        }
    }
    if let Ok(point) = std::env::var("YILAN_SNIP_AUTOTEST_POINT") {
        let point = point.trim();
        if point
            .chars()
            .all(|value| value.is_ascii_digit() || value == ',' || value == '.' || value == '-')
        {
            url.push_str("&point=");
            url.push_str(point);
        }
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
        .build()
        .map_err(|error| format!("覆盖层窗口创建失败（屏 {}）：{error}", display.id))?;
    // 先设层级再显示：少一帧白底（webview 首帧要等前端挂载，窗口本身透明）。
    reveal(app, &window, &format!("覆盖层 {}", display.id), true)?;
    Ok(())
}

/// 延时截图的倒计时 HUD：每屏一个透明窗口，只画倒计时。
/// 不抢焦点（focused:false）+ 不拦鼠标（ignore_cursor_events），保证用户能继续操作菜单。
pub fn present_countdown(
    app: &AppHandle,
    session_id: &str,
    displays: &[DisplayInfo],
    delay_ms: u64,
) -> Result<(), String> {
    close_all(app);
    let mut built = 0;
    for display in displays {
        match build_countdown(app, session_id, display, delay_ms) {
            Ok(()) => built += 1,
            Err(error) => eprintln!("yilan: 倒计时窗口创建失败（屏 {}）：{error}", display.id),
        }
    }
    if built == 0 {
        return Err("没有可用的倒计时窗口".to_string());
    }
    Ok(())
}

fn build_countdown(
    app: &AppHandle,
    session_id: &str,
    display: &DisplayInfo,
    delay_ms: u64,
) -> Result<(), String> {
    let scale = display.scale();
    let url = format!(
        "index.html?overlay={session_id}&display={}&scale={scale}&countdown={delay_ms}",
        display.id
    );
    let countdown_label = format!("{COUNTDOWN_PREFIX}{}", display.id);
    let window = WebviewWindowBuilder::new(app, countdown_label, WebviewUrl::App(url.into()))
        .title("一览截图倒计时")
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
        .focused(false)
        .build()
        .map_err(|error| format!("倒计时窗口创建失败（屏 {}）：{error}", display.id))?;
    // 鼠标穿透：用户可继续开菜单 / 点应用，倒计时只是看得见。
    window
        .set_ignore_cursor_events(true)
        .map_err(|error| format!("倒计时鼠标穿透设置失败（屏 {}）：{error}", display.id))?;
    reveal(app, &window, &format!("倒计时 HUD {}", display.id), false)?;
    Ok(())
}

/// 滚动截图期间设置覆盖层鼠标穿透：窗口保留（Esc 仍可响应），滚轮交给下面的真实窗口。
pub fn set_click_through(app: &AppHandle, enabled: bool) {
    for (label, window) in app.webview_windows() {
        if !label.starts_with(LABEL_PREFIX) {
            continue;
        }
        if let Err(error) = window.set_ignore_cursor_events(enabled) {
            eprintln!("yilan: 覆盖层鼠标穿透设置失败（{label}）：{error}");
        }
    }
}

/// 关闭全部覆盖层与倒计时 HUD（任一窗口确认或取消都走这里）。
pub fn close_all(app: &AppHandle) {
    super::pin_window::end_all_edits();
    for (label, window) in app.webview_windows() {
        if label.starts_with(LABEL_PREFIX) || label.starts_with(COUNTDOWN_PREFIX) {
            let _ = window.close();
        }
    }
}

/// 贴图内再标注窗：复用覆盖层前端（Overlay.svelte）与同一套标注 / 压平逻辑。
/// 窗口尺寸 = 贴图 frame（逻辑点），URL 带 `pinEdit=<id>`，底图走 `snip_pin_edit(action=backdrop)`。
pub fn present_pin_edit(
    app: &AppHandle,
    id: u64,
    frame: &yilan_core::snip::Rect,
    scale: f64,
) -> Result<(), String> {
    let label = format!("{LABEL_PREFIX}pin-{id}");
    if let Some(existing) = app.get_webview_window(&label) {
        let _ = existing.close();
    }
    let url = format!("index.html?overlay=pin-{id}&pinEdit={id}&display=0&scale={scale}");
    let window = WebviewWindowBuilder::new(app, &label, WebviewUrl::App(url.into()))
        .title("一览贴图标注")
        .position(frame.x, frame.y)
        .inner_size(frame.w.max(80.0), frame.h.max(60.0))
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible_on_all_workspaces(true)
        .resizable(false)
        .focused(true)
        .build()
        .map_err(|error| format!("贴图标注窗创建失败：{error}"))?;
    window
        .show()
        .map_err(|error| format!("贴图标注窗显示失败：{error}"))?;
    let _ = window.set_focus();
    crate::window_focus::focus_webview(&window);
    Ok(())
}

/// 关闭指定贴图的再标注窗（提交 / 取消后）。
pub fn close_pin_edit(app: &AppHandle, id: u64) {
    let label = format!("{LABEL_PREFIX}pin-{id}");
    if let Some(window) = app.get_webview_window(&label) {
        let _ = window.close();
    }
}

/// 关闭并等窗口真正消失（延时截图抓屏前必须等，否则 HUD 会被截进去）。
pub fn close_all_blocking(app: &AppHandle) {
    close_all(app);
    for _ in 0..40 {
        let remaining = app
            .webview_windows()
            .keys()
            .filter(|label| label.starts_with(LABEL_PREFIX) || label.starts_with(COUNTDOWN_PREFIX))
            .count();
        if remaining == 0 {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}
