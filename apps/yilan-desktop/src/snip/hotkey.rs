//! 全局快捷键 ⌃⇧S：开始一次截图会话（复用 M3 的注册方式）。

use std::sync::Arc;

use tauri::AppHandle;
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

use super::SnipState;

pub fn install(app: &AppHandle, state: Arc<SnipState>) -> bool {
    let shortcut = Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::KeyS);
    app.global_shortcut()
        .on_shortcut(shortcut, move |_app, _shortcut, event| {
            if event.state() == ShortcutState::Pressed {
                start(&state);
            }
        })
        .is_ok()
}

/// 热键与命令共用入口：未授权时开系统设置深链。
pub fn start(state: &Arc<SnipState>) {
    if !state.permission_granted() {
        eprintln!("yilan: 截图需要屏幕录制权限，正在打开系统设置");
        yilan_platform::snip::permission::open_screen_recording_settings();
        return;
    }
    if let Err(error) = state.begin() {
        eprintln!("yilan: 开始截图会话失败（{}）", error.code());
    }
}
