//! 截图 IPC 命令：开始会话 / 抓取区域 / 取消 / 权限 / 屏幕列表。
//!
//! 覆盖层内部（拖拽、键位、绘制）不经过 IPC，这里是给面板与调试用的窄命令面。

use std::sync::Arc;

use serde::Serialize;
use tauri::State;
use yilan_platform::snip::{permission, DisplayInfo, SnipRect};

use super::{base64, export, RectDto, SnipState};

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

/// 确认出口：最终落盘路径与像素尺寸。
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SnipCommitDto {
    pub path: String,
    pub pixel_w: u32,
    pub pixel_h: u32,
    pub scale: f64,
    pub bytes: usize,
    pub annotations: usize,
}

/// 点（屏本地点，左上原点）。
#[derive(Clone, Copy, Debug, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PointDto {
    pub x: f64,
    pub y: f64,
}

/// 标注样式；字段与契约 §2 `Style` 对齐，未给的走默认值。
#[derive(Clone, Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StyleDto {
    pub color: String,
    pub line_width: f64,
    pub filled: bool,
    pub dashed: bool,
    pub font_size: f64,
    pub bold: bool,
    pub block: f64,
    pub blur_radius: f64,
}

impl Default for StyleDto {
    fn default() -> Self {
        Self {
            color: "#FF3B30".to_string(),
            line_width: 3.0,
            filled: false,
            dashed: false,
            font_size: 16.0,
            bold: false,
            block: 14.0,
            blur_radius: 14.0,
        }
    }
}

/// 覆盖层回传的一条标注。
///
/// 坐标口径：**屏本地点**（左上原点、点单位），合成时先减选区原点再乘 scale，
/// 与 `yilan_core::snip::compose_point` 一致；`kind` 用稳定 slug（如 `rectangle`）。
#[derive(Clone, Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnnotationDto {
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub start: PointDto,
    #[serde(default)]
    pub end: PointDto,
    #[serde(default)]
    pub points: Vec<PointDto>,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub rotation: f64,
    #[serde(default)]
    pub style: StyleDto,
    #[serde(default)]
    pub z: i32,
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

/// 覆盖层背景图：该屏的整屏截图，data URL（PNG）直接给 webview 当底图。
///
/// 选 data URL 而不是临时文件路径：无需给 asset 协议开临时目录作用域；
/// 单屏 2x PNG 约 1.4MB（base64 约 1.9MB），一次 IPC 可以接受。
#[tauri::command]
pub fn snip_overlay_backdrop(
    state: State<'_, Arc<SnipState>>,
    session_id: String,
    display_id: u32,
) -> Result<String, String> {
    let png = state.backdrop_png(&session_id, display_id)?;
    Ok(format!("data:image/png;base64,{}", base64::encode(&png)))
}

/// 确认：合成 → 落盘 → 复制 → 关覆盖层。
///
/// `crop_png_base64` 是覆盖层 canvas 按 scale 压平的整张选区 PNG（含标注）。
/// 有它就直接用（所见即所得，不依赖 Rust 侧合成）；没有就退回「整屏背景裁选区」。
#[tauri::command]
pub async fn snip_commit(
    state: State<'_, Arc<SnipState>>,
    session_id: String,
    display_id: u32,
    rect: RectDto,
    annotations: Vec<AnnotationDto>,
    crop_png_base64: Option<String>,
) -> Result<SnipCommitDto, String> {
    let state = state.inner().clone();
    let region = SnipRect::new(rect.x, rect.y, rect.w, rect.h);
    let flattened = match crop_png_base64 {
        Some(text) if !text.trim().is_empty() => Some(base64::decode(&text)?),
        _ => None,
    };
    tauri::async_runtime::spawn_blocking(move || {
        commit_blocking(
            &state,
            &session_id,
            display_id,
            region,
            &annotations,
            flattened,
        )
    })
    .await
    .map_err(|error| format!("确认截图任务失败：{error}"))?
}

/// 只合成返回预览（data URL），不落盘、不复制、不关窗口。
#[tauri::command]
pub async fn snip_compose_preview(
    state: State<'_, Arc<SnipState>>,
    session_id: String,
    display_id: u32,
    rect: RectDto,
    annotations: Vec<AnnotationDto>,
) -> Result<String, String> {
    let state = state.inner().clone();
    let region = SnipRect::new(rect.x, rect.y, rect.w, rect.h);
    tauri::async_runtime::spawn_blocking(move || {
        let (display, backdrop) = state
            .commit_target(&session_id, display_id)
            .map_err(|error| error.code().to_string())?;
        let png = export::compose_png(
            &backdrop,
            region,
            &to_core_annotations(&annotations),
            display.scale(),
        )?;
        Ok::<String, String>(format!("data:image/png;base64,{}", base64::encode(&png)))
    })
    .await
    .map_err(|error| format!("预览任务失败：{error}"))?
}

fn commit_blocking(
    state: &Arc<SnipState>,
    session_id: &str,
    display_id: u32,
    rect: SnipRect,
    annotations: &[AnnotationDto],
    flattened: Option<Vec<u8>>,
) -> Result<SnipCommitDto, String> {
    let (display, backdrop) = state
        .commit_target(session_id, display_id)
        .map_err(|error| error.code().to_string())?;
    // 确认后立刻撤掉覆盖层：用户先看到桌面，编码与落盘在后面做。
    state.close_overlays();
    let directory = export::quick_save_dir().ok_or_else(|| "找不到用户图片目录".to_string())?;
    let scale = display.scale();
    // 覆盖层 canvas 已按 scale 压平（所见即所得）；没有就由 export::compose_png 烧标注。
    let png = match flattened {
        Some(bytes) => bytes,
        None => export::compose_png(&backdrop, rect, &to_core_annotations(annotations), scale)?,
    };
    let exported = export::publish_png(
        &png,
        scale,
        &directory,
        export::now_ms(),
        state.port.as_ref(),
    )?;
    let global = SnipRect::new(
        display.frame.x + rect.x,
        display.frame.y + rect.y,
        rect.w,
        rect.h,
    );
    state.finish_commit(
        session_id,
        display_id,
        global,
        exported.pixel_w,
        exported.pixel_h,
        &exported.path,
    );
    Ok(SnipCommitDto {
        path: exported.path.to_string_lossy().into_owned(),
        pixel_w: exported.pixel_w,
        pixel_h: exported.pixel_h,
        scale: exported.scale,
        bytes: exported.bytes,
        annotations: annotations.len(),
    })
}

/// 覆盖层 DTO → core 标注（kind slug / color hex / font_size 一一对应）。
///
/// `highlight` 在 core 里没有独立图元：映射成半透明粗 `freehand`（视觉等价，便于合成）。
fn to_core_annotations(annotations: &[AnnotationDto]) -> Vec<yilan_core::snip::Annotation> {
    use yilan_core::snip::{
        Annotation, AnnotationKind, EffectStyle, Point, Rgba, Style, TextStyle,
    };

    annotations
        .iter()
        .enumerate()
        .filter_map(|(index, dto)| {
            let highlight = dto.kind == "highlight";
            let kind = if highlight {
                AnnotationKind::Freehand
            } else {
                AnnotationKind::from_slug(&dto.kind)?
            };
            let mut style = Style {
                color: Rgba::from_hex(&dto.style.color).unwrap_or(Rgba::RED),
                line_width: dto.style.line_width.max(1.0),
                filled: dto.style.filled,
                dashed: dto.style.dashed,
                text: TextStyle {
                    size: Some(dto.style.font_size),
                    bold: dto.style.bold,
                    family: "system".to_string(),
                },
                effect: EffectStyle {
                    block: dto.style.block,
                    blur_radius: dto.style.blur_radius,
                },
            };
            if highlight {
                style.color.a = 128;
                style.line_width *= 6.0;
            }
            Some(Annotation {
                id: index as u64 + 1,
                kind,
                start: Point::new(dto.start.x, dto.start.y),
                end: Point::new(dto.end.x, dto.end.y),
                points: dto.points.iter().map(|p| Point::new(p.x, p.y)).collect(),
                text: dto.text.clone(),
                rotation: dto.rotation,
                style,
                z: dto.z,
            })
        })
        .collect()
}
