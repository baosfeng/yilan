//! 贴图窗 IPC 命令：创建 / 关闭 / 列表 / 隐藏 / 恢复 / 变换。
//!
//! 窗口是原生 NSPanel（`pin_window.rs`），命令面只做参数搬运与状态广播；
//! 面板操作全部调度到主线程，纯状态在 `yilan_core::snip::PinRegistry`。

use std::sync::Arc;

use serde::Serialize;
use tauri::State;

use super::SnipState;

#[derive(Clone, Debug, Serialize)]
pub struct PinDto {
    pub id: u64,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub scale: f64,
    pub alpha: f64,
}

/// 契约 §4：`snip_pin_create`。`bytes` 优先，其次 `path`。
#[tauri::command]
pub fn snip_pin_create(
    state: State<'_, Arc<SnipState>>,
    bytes: Option<Vec<u8>>,
    path: Option<String>,
    x: Option<f64>,
    y: Option<f64>,
    source_text: Option<String>,
) -> Result<u64, String> {
    let state = state.inner().clone();
    let bytes = match (bytes, path) {
        (Some(bytes), _) if !bytes.is_empty() => bytes,
        (_, Some(path)) => {
            std::fs::read(&path).map_err(|error| format!("读取图像失败：{error}"))?
        }
        _ => return Err("缺少图像数据".to_string()),
    };
    #[cfg(target_os = "macos")]
    {
        state.pin_create(super::pin_window::PinRequest {
            bytes,
            x,
            y,
            source_text,
        })
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (bytes, x, y, source_text);
        Err("贴图窗仅支持 macOS".to_string())
    }
}

/// 契约 §4：`snip_pin_close`（默认进恢复池，`destroy=true` 彻底销毁）。
#[tauri::command]
pub fn snip_pin_close(state: State<'_, Arc<SnipState>>, id: u64, destroy: Option<bool>) -> bool {
    let state = state.inner().clone();
    #[cfg(target_os = "macos")]
    {
        state.pin_close(id, destroy.unwrap_or(false)).is_ok()
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (state, id, destroy);
        false
    }
}

/// 契约 §4：`snip_pin_list`。
#[tauri::command]
pub fn snip_pin_list(state: State<'_, Arc<SnipState>>) -> Vec<PinDto> {
    let state = state.inner().clone();
    let registry = state.pin_registry();
    let Ok(pins) = registry.lock() else {
        return Vec::new();
    };
    pins.pins()
        .iter()
        .map(|pin| PinDto {
            id: pin.id,
            x: pin.frame.x,
            y: pin.frame.y,
            w: pin.frame.w,
            h: pin.frame.h,
            scale: pin.scale,
            alpha: pin.alpha,
        })
        .collect()
}

/// 契约 §4：`snip_pin_action`（close / destroy / reset / focus）。
#[tauri::command]
pub fn snip_pin_action(state: State<'_, Arc<SnipState>>, id: u64, action: String) -> bool {
    let state = state.inner().clone();
    #[cfg(target_os = "macos")]
    {
        match action.as_str() {
            "close" => state.pin_close(id, false).is_ok(),
            "destroy" => state.pin_close(id, true).is_ok(),
            "reset" | "focus" => state.pin_key(id, action.as_str()).is_ok(),
            _ => false,
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (state, id, action);
        false
    }
}

/// 契约 §4：`snip_pin_hide_all`。
#[tauri::command]
pub fn snip_pin_hide_all(state: State<'_, Arc<SnipState>>, hidden: bool) -> bool {
    let state = state.inner().clone();
    #[cfg(target_os = "macos")]
    {
        state.pin_hide_all(hidden).is_ok()
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (state, hidden);
        false
    }
}

/// 关闭后按 ⌃⇧V 恢复最近一张（重启不恢复）。
#[tauri::command]
pub fn snip_pin_restore(state: State<'_, Arc<SnipState>>) -> Option<u64> {
    let state = state.inner().clone();
    #[cfg(target_os = "macos")]
    {
        state.pin_restore().ok().flatten()
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = state;
        None
    }
}

/// 调试/自检：按 `1`–`6` 触发变换、`+`/`-` 缩放、`r` 重置。
#[tauri::command]
pub fn snip_pin_key(state: State<'_, Arc<SnipState>>, id: u64, key: String) -> bool {
    let state = state.inner().clone();
    #[cfg(target_os = "macos")]
    {
        key.chars()
            .next()
            .is_some_and(|key| state.pin_key(id, key.to_string()).is_ok())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (state, id, key);
        false
    }
}
