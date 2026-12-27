//! 全局快捷键：⌥⌘V 唤起 / 收起面板，唤起前同步记录目标 App。
//!
//! M12.7：注册结果（ok / occupied / invalid）回传 `ClipStatus`；改键时先注销上一轮
//! 成功注册的键再注册新键，不重复注册、不碰截图热键。

use std::sync::Arc;

use tauri::{AppHandle, Listener};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};
use yilan_core::clipboard::Hotkey;
use yilan_core::snip::hotkey_conflict::{configured_hotkeys, conflict_matrix};
use yilan_platform::clipboard::hotkey::{HotkeyModifier, HotkeySpec};

use super::ClipboardState;

/// 热键运行态：上一轮注册成功的键 + 最近一次可用性结果。
#[derive(Default)]
pub struct HotkeyRuntime {
    registered: Option<Shortcut>,
    /// 上一轮按哪份配置注册（对账 settings:changed：只有 hotkey 真变了才重注册）。
    applied: Option<Hotkey>,
    pub status: HotkeyStatus,
}

impl HotkeyRuntime {
    /// 当前运行的注册结果是否就是这份配置（`None` = 尚未注册过任何配置）。
    pub fn matches(&self, hotkey: &Hotkey) -> bool {
        self.applied.as_ref() == Some(hotkey)
    }

    fn mark_applied(&mut self, hotkey: Hotkey) {
        self.applied = Some(hotkey);
    }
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
    watch(app, Arc::clone(&state));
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
                            crate::clipboard::popup::toggle(app, &handler_state);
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
                    Err(error) => {
                        // D4：区分「与应用内热键冲突」（duplicate）与「被其他应用占用」（occupied）。
                        let current = state.settings.current();
                        let matrix = conflict_matrix(&configured_hotkeys(
                            &current.snip.hotkey,
                            &current.clipboard.hotkey,
                        ));
                        match crate::hotkey_check::in_app_duplicate_detail(&matrix, "clipboard") {
                            Some(detail) => HotkeyStatus {
                                state: "duplicate".to_string(),
                                reason: Some(detail),
                            },
                            None => HotkeyStatus {
                                state: "occupied".to_string(),
                                reason: Some(format!(
                                    "被其他应用占用：快捷键 {} 注册失败（{error}）",
                                    spec.label()
                                )),
                            },
                        }
                    }
                }
            }
        },
    };
    if let Ok(mut runtime) = state.hotkey.lock() {
        runtime.status = status.clone();
        runtime.mark_applied(settings.hotkey);
    }
    status
}

/// 设置页改键走 `settings_patch`（不是 `clipboard_settings_set`），后端在 `settings:changed` 里对账：
/// 只有剪贴板热键真变了才重注册（`apply` 先注销上一轮自己注册的键再注册新键），
/// 其它设置触发的广播不重复注册；结果广播 `clipboard:status` 供设置页回读 `hotkey_state`。
pub fn watch(app: &AppHandle, state: Arc<ClipboardState>) {
    let handle = app.clone();
    app.listen(
        crate::settings::commands::SETTINGS_CHANGED_EVENT,
        move |_event| {
            let next = state.clip_settings().hotkey;
            let unchanged = state
                .hotkey
                .lock()
                .map(|runtime| runtime.matches(&next))
                .unwrap_or(false);
            if unchanged {
                return;
            }
            eprintln!("yilan: 剪贴板热键配置变化，重注册");
            let _ = apply(&handle, &state);
            super::emit_status(&handle, &state);
        },
    );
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runtime_skips_reapply_until_the_hotkey_actually_changes() {
        let mut runtime = HotkeyRuntime::default();
        let default = Hotkey::default();
        assert!(!runtime.matches(&default));
        runtime.mark_applied(default.clone());
        assert!(runtime.matches(&default));
        let other = Hotkey {
            modifiers: vec!["alt".into(), "meta".into()],
            key: "k".into(),
        };
        assert!(!runtime.matches(&other));
        runtime.mark_applied(other.clone());
        assert!(runtime.matches(&other));
        assert!(!runtime.matches(&default));
    }
}
