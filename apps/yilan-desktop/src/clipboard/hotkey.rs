//! 全局快捷键：⌥⌘V 唤起 / 收起面板，唤起前同步记录目标 App。

use std::sync::Arc;

use tauri::{AppHandle, Manager, PhysicalPosition};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};
use yilan_platform::clipboard::hotkey::{HotkeyModifier, HotkeySpec};

use super::ClipboardState;

pub fn install(app: &AppHandle, state: Arc<ClipboardState>) -> bool {
    let settings = state.clip_settings();
    let Some(spec) = HotkeySpec::parse(&settings.hotkey) else {
        eprintln!("yilan: 快捷键配置无效，使用默认值");
        return false;
    };
    let Some(shortcut) = to_shortcut(&spec) else {
        eprintln!("yilan: 不支持的快捷键 {:?}", spec.label());
        return false;
    };
    let handler_state = Arc::clone(&state);
    app.global_shortcut()
        .on_shortcut(shortcut, move |app, _shortcut, event| {
            if event.state() == ShortcutState::Pressed {
                toggle_panel(app, &handler_state);
            }
        })
        .is_ok()
}

fn to_shortcut(spec: &HotkeySpec) -> Option<Shortcut> {
    let mut modifiers = Modifiers::empty();
    for modifier in &spec.modifiers {
        modifiers |= match modifier {
            HotkeyModifier::Alt => Modifiers::ALT,
            HotkeyModifier::Meta => Modifiers::META,
            HotkeyModifier::Ctrl => Modifiers::CONTROL,
            HotkeyModifier::Shift => Modifiers::SHIFT,
        };
    }
    Some(Shortcut::new(Some(modifiers), code_for_key(&spec.key)?))
}

fn code_for_key(key: &str) -> Option<Code> {
    match key {
        "a" => Some(Code::KeyA),
        "b" => Some(Code::KeyB),
        "c" => Some(Code::KeyC),
        "d" => Some(Code::KeyD),
        "e" => Some(Code::KeyE),
        "f" => Some(Code::KeyF),
        "g" => Some(Code::KeyG),
        "h" => Some(Code::KeyH),
        "i" => Some(Code::KeyI),
        "j" => Some(Code::KeyJ),
        "k" => Some(Code::KeyK),
        "l" => Some(Code::KeyL),
        "m" => Some(Code::KeyM),
        "n" => Some(Code::KeyN),
        "o" => Some(Code::KeyO),
        "p" => Some(Code::KeyP),
        "q" => Some(Code::KeyQ),
        "r" => Some(Code::KeyR),
        "s" => Some(Code::KeyS),
        "t" => Some(Code::KeyT),
        "u" => Some(Code::KeyU),
        "v" => Some(Code::KeyV),
        "w" => Some(Code::KeyW),
        "x" => Some(Code::KeyX),
        "y" => Some(Code::KeyY),
        "z" => Some(Code::KeyZ),
        "0" => Some(Code::Digit0),
        "1" => Some(Code::Digit1),
        "2" => Some(Code::Digit2),
        "3" => Some(Code::Digit3),
        "4" => Some(Code::Digit4),
        "5" => Some(Code::Digit5),
        "6" => Some(Code::Digit6),
        "7" => Some(Code::Digit7),
        "8" => Some(Code::Digit8),
        "9" => Some(Code::Digit9),
        _ => None,
    }
}

fn toggle_panel(app: &AppHandle, state: &ClipboardState) {
    let Some(window) = app.get_webview_window(crate::panel::PANEL_LABEL) else {
        return;
    };
    if window.is_visible().unwrap_or(false) {
        let _ = window.hide();
        return;
    }
    // 必须在面板成为 key window 之前记录目标 App。
    state.record_target();
    position_at_bottom(app, &window);
    let _ = window.show();
    let _ = window.set_focus();
}

fn position_at_bottom(app: &AppHandle, window: &tauri::WebviewWindow) {
    let Ok(cursor) = app.cursor_position() else {
        return;
    };
    let Ok(Some(monitor)) = app.monitor_from_point(cursor.x, cursor.y) else {
        return;
    };
    let size = match window.outer_size() {
        Ok(size) => size,
        Err(_) => return,
    };
    let origin = monitor.position();
    let bounds = monitor.size();
    let x = origin.x as f64 + (bounds.width as f64 - size.width as f64) / 2.0;
    let y = origin.y as f64 + bounds.height as f64 - size.height as f64 - 8.0;
    let _ = window.set_position(PhysicalPosition::new(x, y));
}
