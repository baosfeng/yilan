//! 截图 IPC 命令：开始会话 / 抓取区域 / 取消 / 权限 / 屏幕列表。
//!
//! 覆盖层内部（拖拽、键位、绘制）不经过 IPC，这里是给面板与调试用的窄命令面。

use std::sync::Arc;

use serde::Serialize;
use tauri::State;
use yilan_platform::snip::{permission, DisplayInfo, SnipRect};

use super::{RectDto, SnipState};

#[derive(Clone, Debug, Serialize)]
pub struct DisplayDto {
    pub id: u32,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub pixel_w: u32,
    pub pixel_h: u32,
    pub scale: f64,
}

impl From<DisplayInfo> for DisplayDto {
    fn from(display: DisplayInfo) -> Self {
        Self {
            id: display.id,
            x: display.frame.x,
            y: display.frame.y,
            w: display.frame.w,
            h: display.frame.h,
            pixel_w: display.pixel_w,
            pixel_h: display.pixel_h,
            scale: display.scale(),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct SnipBeginDto {
    pub session_id: String,
    pub permission: bool,
    pub displays: Vec<DisplayDto>,
}

#[derive(Clone, Debug, Serialize)]
pub struct SnipCaptureDto {
    pub path: String,
    pub pixel_w: u32,
    pub pixel_h: u32,
    pub scale: f64,
    pub bytes: usize,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct SnipPermissionDto {
    pub screen_recording: bool,
}

/// 开始一次会话：返回所有屏的几何并挂覆盖层；未授权返回 `permission_denied`。
#[tauri::command]
pub fn snip_begin(state: State<'_, Arc<SnipState>>) -> Result<SnipBeginDto, String> {
    let state = state.inner().clone();
    match state.begin() {
        Ok((session_id, displays)) => Ok(SnipBeginDto {
            session_id,
            permission: true,
            displays: displays.into_iter().map(DisplayDto::from).collect(),
        }),
        Err(error) => Err(error.code().to_string()),
    }
}

/// 契约 §4 的命令名（与 `snip_begin` 同义，保留兼容）。
#[tauri::command]
pub fn snip_capture_begin(state: State<'_, Arc<SnipState>>) -> Result<SnipBeginDto, String> {
    snip_begin(state)
}

/// 抓取指定屏幕上的区域：落盘 + 复制剪贴板，标注留空。
#[tauri::command]
pub async fn snip_capture_region(
    state: State<'_, Arc<SnipState>>,
    session_id: String,
    display_id: u32,
    rect: RectDto,
) -> Result<SnipCaptureDto, String> {
    let state = state.inner().clone();
    let region = SnipRect::new(rect.x, rect.y, rect.w, rect.h);
    tauri::async_runtime::spawn_blocking(move || {
        state.capture_region(&session_id, display_id, region)
    })
    .await
    .map_err(|error| format!("截图任务失败：{error}"))?
    .map(|outcome| SnipCaptureDto {
        path: outcome.path.to_string_lossy().into_owned(),
        pixel_w: outcome.pixel_w,
        pixel_h: outcome.pixel_h,
        scale: outcome.scale,
        bytes: outcome.bytes,
    })
    .map_err(|error| error.code().to_string())
}

/// 取消会话（覆盖层随之撤下）。
#[tauri::command]
pub fn snip_cancel(state: State<'_, Arc<SnipState>>, session_id: Option<String>) -> bool {
    let state = state.inner().clone();
    state.close_overlays();
    state.cancel_session(session_id.as_deref())
}

/// 只读权限探测（preflight，不弹窗）。
#[tauri::command]
pub fn snip_permission_status() -> SnipPermissionDto {
    SnipPermissionDto {
        screen_recording: permission::screen_recording_granted(),
    }
}

/// 显式申请权限：只能挂在用户点击上。
#[tauri::command]
pub fn snip_permission_request() -> bool {
    permission::request_screen_recording()
}

/// 打开系统设置「屏幕录制」。
#[tauri::command]
pub fn snip_permission_open_settings() -> bool {
    permission::open_screen_recording_settings()
}

/// 当前屏幕列表（含像素尺寸与缩放比）。
#[tauri::command]
pub fn snip_displays() -> Vec<DisplayDto> {
    yilan_platform::snip::list_displays()
        .into_iter()
        .map(DisplayDto::from)
        .collect()
}
