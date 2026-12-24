//! 贴图窗 IPC 命令：创建 / 关闭 / 列表 / 隐藏 / 恢复 / 变换 / 分组 / 穿透 / 再标注。
//!
//! 窗口是原生 NSPanel（`pin_window.rs`），命令面只做参数搬运与状态广播；
//! 面板操作全部调度到主线程，纯状态在 `yilan_core::snip::PinRegistry`。

use std::sync::Arc;

use serde::Serialize;
use tauri::State;
use yilan_core::snip::pin_content::{color_swatch, PinContent, PIN_COLOR_SWATCH_PX};

use super::{base64, pin_input, SnipState};

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PinDto {
    pub id: u64,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub scale: f64,
    pub alpha: f64,
    pub group: Option<String>,
    pub click_through: bool,
    pub rotated: u8,
    pub hidden: bool,
    /// M16.2：内容来源类型（图片 / 文本 / 文件 / 颜色）。
    pub content: PinContent,
}

/// 贴图内再标注（`snip_pin_edit`）的返回：backdrop 给底图，commit/cancel 只回 applied。
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PinEditDto {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    pub width: u32,
    pub height: u32,
    pub scale: f64,
    pub applied: bool,
}

/// 契约 §4：`snip_pin_create`。`bytes` → `png_base64` → `path` 依次取第一个可用的。
#[tauri::command]
// Tauri 命令的参数签名就是 IPC 契约，参数多于此阈值是正常形态。
#[allow(clippy::too_many_arguments)]
pub fn snip_pin_create(
    state: State<'_, Arc<SnipState>>,
    bytes: Option<Vec<u8>>,
    path: Option<String>,
    x: Option<f64>,
    y: Option<f64>,
    source_text: Option<String>,
    png_base64: Option<String>,
    group: Option<String>,
) -> Result<u64, String> {
    #[cfg(not(target_os = "macos"))]
    let _ = &state;
    #[cfg(target_os = "macos")]
    let state = state.inner().clone();
    let bytes = match (bytes, png_base64, path) {
        (Some(bytes), _, _) if !bytes.is_empty() => bytes,
        (_, Some(text), _) if !text.trim().is_empty() => base64::decode(&text)?,
        (_, _, Some(path)) => {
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
            group,
            id: None,
            frame: None,
            scale: None,
            alpha: None,
            rotated: None,
            click_through: None,
            hidden: None,
            content: PinContent::Image,
        })
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (bytes, x, y, source_text, group);
        Err("贴图窗仅支持 macOS".to_string())
    }
}

/// M16.2：剪贴板文本 → 文字贴图（系统字体渲染为位图，支持中文换行 / 深浅色 / Retina）。
#[tauri::command]
pub async fn snip_pin_create_text(
    state: State<'_, Arc<SnipState>>,
    text: String,
    x: Option<f64>,
    y: Option<f64>,
) -> Result<u64, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let (text, content) = pin_input::plan_text(&text)?;
        let dark = yilan_platform::snip::pin_render::prefers_dark();
        let buffer = yilan_platform::snip::pin_render::render_text(&text, dark)?;
        let bytes = pin_input::encode_png(&buffer)?;
        // source_text 写原文：贴图窗 ⌘⇧C「复制来源」仍可用。
        state.pin_create_content(bytes, x, y, Some(text), content)
    })
    .await
    .map_err(|error| format!("贴图任务失败：{error}"))?
}

/// M16.2：文件 → 贴图。`snip.pinDisplayImageFiles=true` 且是可解码图片 → 原图；
/// 否则（开关关闭 / 非图片 / 当前解码器不支持的图片格式）→ NSWorkspace 文件图标。
#[tauri::command]
pub async fn snip_pin_create_file(
    state: State<'_, Arc<SnipState>>,
    path: String,
    x: Option<f64>,
    y: Option<f64>,
) -> Result<u64, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let display_image_files = crate::settings::SettingsStore::new()
            .current()
            .snip
            .pin_display_image_files;
        let plan =
            pin_input::plan_file(&path, display_image_files, |candidate| candidate.is_file())?;
        let content = PinContent::File {
            path: plan.path.clone(),
        };
        let bytes = match plan.mode {
            pin_input::FilePinMode::Original => {
                let raw =
                    std::fs::read(&plan.path).map_err(|error| format!("读取图片失败：{error}"))?;
                // 只验图片格式头是否可解码；完整解码在建窗时做，失败回落文件图标。
                let decodable = image::ImageReader::new(std::io::Cursor::new(&raw))
                    .with_guessed_format()
                    .ok()
                    .and_then(|reader| reader.into_dimensions().ok())
                    .is_some();
                if decodable {
                    raw
                } else {
                    let icon = yilan_platform::snip::pin_render::render_file_icon(&plan.path)?;
                    pin_input::encode_png(&icon)?
                }
            }
            pin_input::FilePinMode::Icon => {
                let icon = yilan_platform::snip::pin_render::render_file_icon(&plan.path)?;
                pin_input::encode_png(&icon)?
            }
        };
        state.pin_create_content(bytes, x, y, None, content)
    })
    .await
    .map_err(|error| format!("贴图任务失败：{error}"))?
}

/// M16.2：颜色值（#RGB / #RRGGBB）→ 色块贴图。
#[tauri::command]
pub async fn snip_pin_create_color(
    state: State<'_, Arc<SnipState>>,
    hex: String,
    x: Option<f64>,
    y: Option<f64>,
) -> Result<u64, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let (hex, content) = pin_input::plan_color(&hex)?;
        let swatch = color_swatch(&hex, PIN_COLOR_SWATCH_PX)
            .ok_or_else(|| format!("无效的颜色值：{hex}"))?;
        let bytes = pin_input::encode_png(&swatch)?;
        state.pin_create_content(bytes, x, y, Some(hex), content)
    })
    .await
    .map_err(|error| format!("贴图任务失败：{error}"))?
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
            group: pin.group.clone(),
            click_through: pin.click_through,
            rotated: pin.rotated,
            hidden: pins.pin_hidden(pin),
            content: pin.content.clone(),
        })
        .collect()
}

/// 契约 §4：`snip_pin_action`（close / destroy / reset / focus / edit / clickThrough / normal /
/// groupHide / groupShow / groupToggle / groupClose）。
/// 分组动作读 `group`，其余读 `id`；`clickThrough` 按当前态取反，`normal` 固定找回普通态。
#[tauri::command]
pub fn snip_pin_action(
    state: State<'_, Arc<SnipState>>,
    id: u64,
    action: String,
    group: Option<String>,
) -> bool {
    let state = state.inner().clone();
    #[cfg(target_os = "macos")]
    {
        let click_through = state.pin_registry().lock().ok().and_then(|pins| {
            pins.pins()
                .iter()
                .find(|pin| pin.id == id)
                .map(|pin| pin.click_through)
        });
        match action.as_str() {
            "close" => state.pin_close(id, false).is_ok(),
            "destroy" => state.pin_close(id, true).is_ok(),
            "reset" | "focus" => state.pin_key(id, action.as_str()).is_ok(),
            // 与贴图窗内空格同一入口：打开覆盖层风格再标注窗。
            "edit" => state.pin_key(id, " ").is_ok(),
            "clickThrough" => click_through
                .is_some_and(|current| state.pin_set_click_through(id, !current).unwrap_or(false)),
            "normal" => state.pin_set_click_through(id, false).unwrap_or(false),
            "groupHide" | "groupShow" | "groupToggle" | "groupClose" => {
                let action = action.trim_start_matches("group");
                let action = if action.is_empty() {
                    ""
                } else if action == "Hide" {
                    "hide"
                } else if action == "Show" {
                    "show"
                } else if action == "Toggle" {
                    "toggle"
                } else if action == "Close" {
                    "close"
                } else {
                    action
                };
                group
                    .as_deref()
                    .is_some_and(|group| state.pin_group_action(group, action).unwrap_or(false))
            }
            _ => false,
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (state, id, action, group);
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

/// 按 ⌃⇧V 恢复最近关闭的一张（或由热键先找回穿透贴图）。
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

/// 调试/自检：按 `1`–`6` 触发变换、`+`/`-` 缩放、`r` 重置、空格进再标注。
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

/// 贴图内再标注（M11.6）：action = backdrop / commit / cancel。
/// backdrop → `{ image, width, height, scale }`；commit 传 `png_base64` 压平图并写回贴图。
#[tauri::command]
pub fn snip_pin_edit(
    state: State<'_, Arc<SnipState>>,
    id: u64,
    action: String,
    png_base64: Option<String>,
) -> Result<PinEditDto, String> {
    let state = state.inner().clone();
    #[cfg(target_os = "macos")]
    {
        match action.as_str() {
            "backdrop" => {
                let (png, width, height, scale) = state.pin_edit_backdrop(id)?;
                Ok(PinEditDto {
                    image: Some(format!("data:image/png;base64,{}", base64::encode(&png))),
                    width,
                    height,
                    scale,
                    applied: false,
                })
            }
            "commit" => {
                let text = png_base64.ok_or_else(|| "缺少编辑结果图片".to_string())?;
                let png = base64::decode(&text)?;
                state.pin_edit_commit(id, png)?;
                Ok(PinEditDto {
                    image: None,
                    width: 0,
                    height: 0,
                    scale: 1.0,
                    applied: true,
                })
            }
            "cancel" => {
                state.pin_edit_cancel(id)?;
                Ok(PinEditDto {
                    image: None,
                    width: 0,
                    height: 0,
                    scale: 1.0,
                    applied: false,
                })
            }
            _ => Err(format!("未知的贴图编辑动作：{action}")),
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (state, id, action, png_base64);
        Err("贴图窗仅支持 macOS".to_string())
    }
}
