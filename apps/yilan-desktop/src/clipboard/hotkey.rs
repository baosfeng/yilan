//! 全局快捷键：⌥⌘V 唤起 / 收起面板，唤起前同步记录目标 App。
//!
//! M12.7：注册结果（ok / occupied / invalid）回传 `ClipStatus`；改键时先注销上一轮
//! 成功注册的键再注册新键，不重复注册、不碰截图热键。

use std::sync::Arc;

use tauri::{AppHandle, Manager, PhysicalPosition};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};
use yilan_platform::clipboard::hotkey::{HotkeyModifier, HotkeySpec};

use super::ClipboardState;

/// 热键运行态：上一轮注册成功的键 + 最近一次可用性结果。
#[derive(Default)]
pub struct HotkeyRuntime {
    registered: Option<Shortcut>,
    pub status: HotkeyStatus,
}

/// 可用性：state 取 ok / occupied / invalid；reason 是可展示的中文原因。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HotkeyStatus {
    pub state: String,
    pub reason: Option<String>,
}

impl Default for HotkeyStatus {
    fn default() -> Self {
        Self {
            state: "invalid".to_string(),
            reason: Some("快捷键尚未注册".to_string()),
        }
    }
}

/// 启动注册：返回是否可用（失败原因写入 state.hotkey，并由 ClipStatus 回传）。
pub fn install(app: &AppHandle, state: Arc<ClipboardState>) -> bool {
    let status = apply(app, &state);
    if status.state != "ok" {
        eprintln!(
            "yilan: 剪贴板快捷键不可用（{}）：{}",
            status.state,
            status.reason.as_deref().unwrap_or("—")
        );
    }
    status.state == "ok"
}

/// 重注册：先注销上一轮自己注册的键，再按当前设置注册；失败不重试。
pub fn apply(app: &AppHandle, state: &Arc<ClipboardState>) -> HotkeyStatus {
    if let Ok(mut runtime) = state.hotkey.lock() {
        if let Some(previous) = runtime.registered.take() {
            if let Err(error) = app.global_shortcut().unregister(previous) {
                eprintln!("yilan: 剪贴板热键注销失败（{error}）");
            }
        }
    }
    let settings = state.clip_settings();
    let status = match HotkeySpec::parse(&settings.hotkey) {
        None => HotkeyStatus {
            state: "invalid".to_string(),
            reason: Some("快捷键配置无效：按键为空".to_string()),
        },
        Some(spec) => match to_shortcut(&spec) {
            None => HotkeyStatus {
                state: "invalid".to_string(),
                reason: Some(format!("不支持的按键：{}", spec.label())),
            },
            Some(shortcut) => {
                let handler_state = Arc::clone(state);
                match app
                    .global_shortcut()
                    .on_shortcut(shortcut, move |app, _key, event| {
                        if event.state() == ShortcutState::Pressed {
                            toggle_panel(app, &handler_state);
                        }
                    }) {
                    Ok(()) => {
                        if let Ok(mut runtime) = state.hotkey.lock() {
                            runtime.registered = Some(shortcut);
                        }
                        HotkeyStatus {
                            state: "ok".to_string(),
                            reason: None,
                        }
                    }
                    Err(error) => HotkeyStatus {
                        state: "occupied".to_string(),
                        reason: Some(format!(
                            "快捷键 {} 注册失败，可能被其他应用占用：{error}",
                            spec.label()
                        )),
                    },
                }
            }
        },
    };
    if let Ok(mut runtime) = state.hotkey.lock() {
        runtime.status = status.clone();
    }
    status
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
