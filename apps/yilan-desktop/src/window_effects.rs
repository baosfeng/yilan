//! 原生窗口外观（macOS）：NSGlassEffectView 液态玻璃（macOS 26+），旧系统回退
//! NSVisualEffectView 毛玻璃；透明标题栏与深浅色同步。
//!
//! 前端只负责半透明叠色；窗口背后壁纸的系统级折射 / 模糊由原生材质提供。
//! 材质只在 macOS 生效，其它平台为空操作；失败只记日志，不阻断窗口创建。

use std::sync::Arc;

use tauri::{AppHandle, Manager, Theme, WebviewWindow};

use crate::settings::SettingsStore;

/// 面板圆角（逻辑 pt），与前端 `.panel` 的圆角一致。
#[cfg(target_os = "macos")]
const PANEL_RADIUS: f64 = 16.0;
/// 设置窗口圆角（逻辑 pt），贴合 macOS 原生窗口圆角。
#[cfg(target_os = "macos")]
const SETTINGS_RADIUS: f64 = 12.0;

/// 开发 / 截图逃生口：设置后跳过 NSGlassEffectView，强行走旧 NSVisualEffectView 分支，
/// 用来在 macOS 26+ 上验证降级路径与对比两种材质。
#[cfg(target_os = "macos")]
const DISABLE_LIQUID_GLASS_ENV: &str = "YILAN_DISABLE_LIQUID_GLASS";

/// 一个窗口的原生材质规格：液态玻璃用圆角，旧回退路径用材质 / 状态 / 圆角。
#[cfg(target_os = "macos")]
#[derive(Clone, Copy)]
struct MaterialSpec {
    /// 日志里的窗口名（面板 / 设置窗口）。
    name: &'static str,
    /// 面板 16 / 设置窗口 12，与前端圆角一致。
    radius: f64,
    /// 回退 NSVisualEffectView 的材质。
    material: window_vibrancy::NSVisualEffectMaterial,
    /// 回退 NSVisualEffectView 的状态。
    state: window_vibrancy::NSVisualEffectState,
}

/// 面板：`Active` 让面板显示期间保持通透（面板失焦即隐藏，不需要随窗口失活变淡）。
#[cfg(target_os = "macos")]
const PANEL_SPEC: MaterialSpec = MaterialSpec {
    name: "面板",
    radius: PANEL_RADIUS,
    material: window_vibrancy::NSVisualEffectMaterial::Popover,
    state: window_vibrancy::NSVisualEffectState::Active,
};

/// 设置窗口：`FollowsWindowActiveState` 让窗口失焦时像原生设置窗口一样变淡。
#[cfg(target_os = "macos")]
const SETTINGS_SPEC: MaterialSpec = MaterialSpec {
    name: "设置窗口",
    radius: SETTINGS_RADIUS,
    material: window_vibrancy::NSVisualEffectMaterial::UnderWindowBackground,
    state: window_vibrancy::NSVisualEffectState::FollowsWindowActiveState,
};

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

/// 给面板窗口铺原生材质：macOS 26+ 用 `NSGlassEffectView` 液态玻璃（Regular，圆角 16），
/// 旧系统 / 创建失败回退 `NSVisualEffectView` Popover（圆角 16）。
pub fn apply_panel_material(window: &WebviewWindow) {
    #[cfg(target_os = "macos")]
    {
        let target = window.clone();
        on_main_thread(window, move || apply_macos_material(&target, PANEL_SPEC));
    }
    #[cfg(not(target_os = "macos"))]
    let _ = window;
}

/// 给设置窗口铺原生材质：液态玻璃圆角 12；回退 `UnderWindowBackground`（含透明标题栏下方）。
pub fn apply_settings_material(window: &WebviewWindow) {
    #[cfg(target_os = "macos")]
    {
        let target = window.clone();
        on_main_thread(window, move || apply_macos_material(&target, SETTINGS_SPEC));
    }
    #[cfg(not(target_os = "macos"))]
    let _ = window;
}

/// 主线程：先清掉可能存在的旧材质（重复应用不叠层），再试液态玻璃，不行回退毛玻璃。
#[cfg(target_os = "macos")]
fn apply_macos_material(window: &WebviewWindow, spec: MaterialSpec) {
    let _ = window_vibrancy::clear_liquid_glass(window);
    let _ = window_vibrancy::clear_vibrancy(window);
    if try_apply_liquid_glass(window, spec) {
        return;
    }
    if let Err(err) =
        window_vibrancy::apply_vibrancy(window, spec.material, Some(spec.state), Some(spec.radius))
    {
        eprintln!("yilan: {} 毛玻璃应用失败 {err}", spec.name);
    } else {
        log_fallback_layer(window, spec);
    }
}

/// macOS 26+：在 contentView（WryWebViewParent）里、WKWebView 下方挂 NSGlassEffectView。
/// 运行时按类名探测（旧系统没有这个类，不能直接实例化）；禁用 / 不存在 / 应用失败返回 false，
/// 调用方回退 NSVisualEffectView。成功时把视图层级写进日志作为实证。
#[cfg(target_os = "macos")]
fn try_apply_liquid_glass(window: &WebviewWindow, spec: MaterialSpec) -> bool {
    use objc2::runtime::AnyClass;
    use window_vibrancy::LiquidGlassOptions;

    if std::env::var_os(DISABLE_LIQUID_GLASS_ENV).is_some() {
        eprintln!(
            "yilan: {} {DISABLE_LIQUID_GLASS_ENV} 已设置，跳过 NSGlassEffectView，使用 NSVisualEffectView",
            spec.name
        );
        return false;
    }
    if AnyClass::get(c"NSGlassEffectView").is_none() {
        eprintln!(
            "yilan: {} 当前系统没有 NSGlassEffectView（需 macOS 26+），回退 NSVisualEffectView",
            spec.name
        );
        return false;
    }

    // Regular：标准液态玻璃（自适应浅/深色、折射 + 边缘高光）。interactive 在 macOS 27+
    // 生效，让作为交互控件容器的整窗玻璃对指针有高光响应（macOS 26 上自动忽略）。
    let style = glass_style();
    let options = LiquidGlassOptions::new(style)
        .radius(spec.radius)
        .interactive(true);
    match window_vibrancy::apply_liquid_glass(window, options) {
        Ok(()) => {
            log_glass_layer(window, spec, style);
            true
        }
        Err(err) => {
            eprintln!(
                "yilan: {} NSGlassEffectView 应用失败（{err}），回退 NSVisualEffectView",
                spec.name
            );
            false
        }
    }
}

/// 默认 Regular（可读性优先）；`YILAN_GLASS_STYLE=clear` 可切到 Clear 做真机对照。
#[cfg(target_os = "macos")]
fn glass_style() -> window_vibrancy::NSGlassEffectViewStyle {
    glass_style_for(std::env::var("YILAN_GLASS_STYLE").ok().as_deref())
}

#[cfg(target_os = "macos")]
fn glass_style_for(value: Option<&str>) -> window_vibrancy::NSGlassEffectViewStyle {
    use window_vibrancy::NSGlassEffectViewStyle;
    match value {
        Some(value) if value.eq_ignore_ascii_case("clear") => NSGlassEffectViewStyle::Clear,
        _ => NSGlassEffectViewStyle::Regular,
    }
}

/// 实测证据：遍历 contentView 的直接子视图，确认 NSGlassEffectView（window-vibrancy 挂的是
/// 标记子类 `NSGlassEffectViewTagged`）确实进入视图层级，且排在 WKWebView 下方。
#[cfg(target_os = "macos")]
fn log_glass_layer(
    window: &WebviewWindow,
    spec: MaterialSpec,
    style: window_vibrancy::NSGlassEffectViewStyle,
) {
    let Some((names, bounds)) = content_subviews(window) else {
        eprintln!(
            "yilan: {} 取不到原生 contentView，无法确认液态玻璃层级",
            spec.name
        );
        return;
    };
    match glass_index(&names) {
        Some(index) => eprintln!(
            "yilan: {} 液态玻璃已挂载：NSGlassEffectView style={style:?} subview[{index}]/{}，圆角 {}pt，contentView {}x{}，子视图 {:?}",
            spec.name,
            names.len(),
            spec.radius,
            bounds.size.width,
            bounds.size.height,
            names
        ),
        None => eprintln!(
            "yilan: {} 液态玻璃挂载后层级中未见 NSGlassEffectView，子视图 {:?}",
            spec.name, names
        ),
    }
}

/// 回退路径的层级实证：NSVisualEffectView（window-vibrancy 的标记子类）在 contentView 子视图里。
#[cfg(target_os = "macos")]
fn log_fallback_layer(window: &WebviewWindow, spec: MaterialSpec) {
    let Some((names, _)) = content_subviews(window) else {
        eprintln!(
            "yilan: {} 取不到原生 contentView，无法确认毛玻璃层级",
            spec.name
        );
        return;
    };
    let mounted = names.iter().any(|name| name.contains("NSVisualEffectView"));
    eprintln!(
        "yilan: {} 已回退 NSVisualEffectView 毛玻璃 mounted={mounted}，圆角 {}pt，子视图 {:?}",
        spec.name, spec.radius, names
    );
}

/// contentView 的直接子视图类名与 bounds；取不到返回 None。
#[cfg(target_os = "macos")]
fn content_subviews(window: &WebviewWindow) -> Option<(Vec<String>, objc2_foundation::NSRect)> {
    let ptr = window.ns_view().ok()?;
    if ptr.is_null() {
        return None;
    }
    let view: &objc2_app_kit::NSView = unsafe { &*(ptr as *const objc2_app_kit::NSView) };
    Some((direct_subview_classes(view), view.bounds()))
}

/// contentView 直接子视图的类名（诊断日志 / 单测用）。
#[cfg(target_os = "macos")]
fn direct_subview_classes(view: &objc2_app_kit::NSView) -> Vec<String> {
    use objc2::runtime::AnyObject;
    view.subviews()
        .iter()
        .map(|subview| {
            let object = unsafe { &*(&*subview as *const _ as *const AnyObject) };
            object.class().name().to_string_lossy().into_owned()
        })
        .collect()
}

/// 子视图类名里找液态玻璃：`NSGlassEffectView` 及其子类（`NSGlassEffectViewTagged`）都算。
#[cfg(target_os = "macos")]
fn glass_index(names: &[String]) -> Option<usize> {
    names
        .iter()
        .position(|name| name.contains("NSGlassEffectView"))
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

    #[cfg(target_os = "macos")]
    fn class_names(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_string()).collect()
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn glass_layer_is_identified_in_subview_classes() {
        assert_eq!(
            glass_index(&class_names(&["NSGlassEffectViewTagged", "WryWebView"])),
            Some(0),
            "window-vibrancy 的标记子类算液态玻璃"
        );
        assert_eq!(
            glass_index(&class_names(&["NSGlassEffectView"])),
            Some(0),
            "系统原类也算"
        );
        assert_eq!(
            glass_index(&class_names(&["NSVisualEffectViewTagged", "WryWebView"])),
            None,
            "旧回退材质不能被认成液态玻璃"
        );
        assert_eq!(glass_index(&[]), None);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn glass_style_defaults_to_regular_and_accepts_clear() {
        use window_vibrancy::NSGlassEffectViewStyle;
        assert_eq!(glass_style_for(None), NSGlassEffectViewStyle::Regular);
        assert_eq!(
            glass_style_for(Some("clear")),
            NSGlassEffectViewStyle::Clear
        );
        assert_eq!(
            glass_style_for(Some("Clear")),
            NSGlassEffectViewStyle::Clear
        );
        assert_eq!(
            glass_style_for(Some("bogus")),
            NSGlassEffectViewStyle::Regular
        );
    }
}
