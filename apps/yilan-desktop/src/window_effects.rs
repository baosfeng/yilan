//! 原生窗口外观（macOS）：NSVisualEffectView 毛玻璃、透明标题栏与深浅色同步。
//!
//! 前端只负责半透明叠色；窗口背后壁纸的系统级模糊由原生材质提供。
//! 材质只在 macOS 生效，其它平台为空操作；失败只记日志，不阻断窗口创建。

use std::sync::Arc;

use tauri::{AppHandle, Manager, Theme, WebviewWindow};

use crate::settings::SettingsStore;

/// 面板圆角（逻辑 pt），与前端 `.panel` 的圆角一致。
const PANEL_RADIUS: f64 = 16.0;
/// 设置窗口圆角（逻辑 pt），贴合 macOS 原生窗口圆角。
const SETTINGS_RADIUS: f64 = 12.0;

/// NSVisualEffectView 必须在主线程挂载。正常路径（启动建面板 / 托盘开设置）已在主线程，
/// 直接执行；开发逃生口 `YILAN_OPEN_SETTINGS` 会在子线程调 `open`，此时派发到主线程并
/// 等它完成（最多 3 秒），保证窗口 `show` 之前材质已就位。
#[cfg(target_os = "macos")]
fn on_main_thread<F: FnOnce() + Send + 'static>(window: &WebviewWindow, action: F) {
    use objc2_foundation::MainThreadMarker;
    if MainThreadMarker::new().is_some() {
        action();
        return;
    }
    let (done, wait) = std::sync::mpsc::channel::<()>();
    let dispatched = window.run_on_main_thread(move || {
        action();
        let _ = done.send(());
    });
    if let Err(err) = dispatched {
        eprintln!("yilan: 窗口材质派发主线程失败 {err}");
        return;
    }
    if wait
        .recv_timeout(std::time::Duration::from_secs(3))
        .is_err()
    {
        eprintln!("yilan: 窗口材质等待主线程超时");
    }
}

/// 给面板窗口铺原生毛玻璃：Popover 材质自适应浅/深色，圆角 16 裁出浮层形状。
/// `Active` 让面板显示期间保持通透（面板失焦即隐藏，不需要随窗口失活变淡）。
pub fn apply_panel_material(window: &WebviewWindow) {
    #[cfg(target_os = "macos")]
    {
        use window_vibrancy::{apply_vibrancy, NSVisualEffectMaterial, NSVisualEffectState};
        let target = window.clone();
        on_main_thread(window, move || {
            if let Err(err) = apply_vibrancy(
                &target,
                NSVisualEffectMaterial::Popover,
                Some(NSVisualEffectState::Active),
                Some(PANEL_RADIUS),
            ) {
                eprintln!("yilan: 面板毛玻璃应用失败 {err}");
            }
        });
    }
    #[cfg(not(target_os = "macos"))]
    let _ = window;
}

/// 给设置窗口铺原生毛玻璃：整窗材质（含透明标题栏下方），
/// `FollowsWindowActiveState` 让窗口失焦时像原生设置窗口一样变淡。
pub fn apply_settings_material(window: &WebviewWindow) {
    #[cfg(target_os = "macos")]
    {
        use window_vibrancy::{apply_vibrancy, NSVisualEffectMaterial, NSVisualEffectState};
        let target = window.clone();
        on_main_thread(window, move || {
            if let Err(err) = apply_vibrancy(
                &target,
                NSVisualEffectMaterial::UnderWindowBackground,
                Some(NSVisualEffectState::FollowsWindowActiveState),
                Some(SETTINGS_RADIUS),
            ) {
                eprintln!("yilan: 设置窗口毛玻璃应用失败 {err}");
            }
        });
    }
    #[cfg(not(target_os = "macos"))]
    let _ = window;
}

/// `appearance.theme` → 原生外观，与前端 `resolveScheme` 同一口径：
/// `dark` → Dark，`light` → Light，`system` → None（跟随系统）；
/// `apple` / `graphite` / `cream` 是旧主题值，M8 起按浅色渲染。
fn theme_for(value: &str) -> Option<Theme> {
    match value {
        "dark" => Some(Theme::Dark),
        "system" => None,
        _ => Some(Theme::Light),
    }
}

/// 按当前设置同步原生外观。macOS 的 NSAppearance 是应用级的，面板与设置窗口一起生效；
/// `system` 时交回系统，系统深浅色切换由 AppKit 跟随。
pub fn sync_theme(app: &AppHandle) {
    let Some(store) = app.try_state::<Arc<SettingsStore>>() else {
        return;
    };
    let theme = theme_for(&store.current().appearance.theme);
    for label in [
        crate::panel::PANEL_LABEL,
        crate::settings::window::SETTINGS_LABEL,
    ] {
        if let Some(window) = app.get_webview_window(label) {
            if let Err(err) = window.set_theme(theme) {
                eprintln!("yilan: 同步窗口外观失败 {err}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_matches_frontend_resolution() {
        assert_eq!(theme_for("dark"), Some(Theme::Dark));
        assert_eq!(theme_for("light"), Some(Theme::Light));
        assert_eq!(theme_for("system"), None);
        assert_eq!(theme_for("apple"), Some(Theme::Light), "旧主题按浅色渲染");
        assert_eq!(theme_for("graphite"), Some(Theme::Light));
        assert_eq!(theme_for("cream"), Some(Theme::Light));
    }
}
