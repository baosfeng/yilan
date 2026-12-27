//! 截图 IPC 命令：开始会话 / 抓取区域 / 取消 / 权限 / 屏幕列表。
//!
//! 覆盖层内部（拖拽、键位、绘制）不经过 IPC，这里是给面板与调试用的窄命令面。

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};
use yilan_platform::snip::{permission, DisplayInfo, SnipRect};

use super::{base64, commit_flow, export, scroll, upload, RectDto, SnipMode, SnipState};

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
/// 覆盖层窗口候选（本屏本地点、已裁到屏内；dock = 整屏 Dock 容器）。
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowViewDto {
    pub id: u32,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub owner: String,
    pub title: String,
    pub layer: i32,
    pub dock: bool,
}

/// 覆盖层启动载荷：整屏底图（data URL）+ 该屏窗口候选。
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlayBackdropDto {
    pub image: String,
    pub windows: Vec<WindowViewDto>,
}

#[derive(Clone, Debug, Serialize)]
pub struct SnipCaptureDto {
    pub path: String,
    pub pixel_w: u32,
    pub pixel_h: u32,
    pub scale: f64,
    pub bytes: usize,
}

/// 控件级命中（控件层悬停）：屏本地点，已裁到屏/窗口。
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ControlHitDto {
    pub role: String,
    pub title: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// 多选区竖向拼合抓取结果（`snip_capture_regions`）。
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MultiCaptureDto {
    pub path: String,
    pub pixel_w: u32,
    pub pixel_h: u32,
    pub scale: f64,
    pub bytes: usize,
    pub regions: usize,
    pub gap_px: u32,
    pub saved: bool,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct SnipPermissionDto {
    pub screen_recording: bool,
    /// M16.4：辅助功能权限（AX 控件探测；未授权时控件层回退窗口层）。
    pub accessibility: bool,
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
    /// M16.1：是否落盘。仅复制且未开启 autoSaveAfterCopy 时为 false（path 为空、bytes 为剪贴板载荷字节数）。
    #[serde(default)]
    pub saved: bool,
    /// M16.4：本次提交后覆盖层是否保持打开（已落盘且 `snip.afterCapture.showQuickActions=true`），
    /// 由前端展示快速动作条；false = 旧行为，已自动关闭。
    #[serde(default)]
    pub quick_actions: bool,
}

/// 点（屏本地点，左上原点）。
#[derive(Clone, Copy, Debug, Default, serde::Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PointDto {
    pub x: f64,
    pub y: f64,
}

/// 标注样式；字段与契约 §2 `Style` 对齐，未给的走默认值。
#[derive(Clone, Debug, serde::Deserialize, Serialize)]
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
    /// 聚光灯羽化（pt）。
    pub feather: f64,
    /// 水印透明度（0–1）。
    pub opacity: f64,
    /// 箭头样式 slug（standard / double / filled）。
    pub arrow_style: String,
    /// 画笔平滑（缺省 true）。
    pub smooth: bool,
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
            feather: 24.0,
            opacity: 0.32,
            arrow_style: "standard".to_string(),
            smooth: false,
        }
    }
}

/// 覆盖层回传的一条标注。
///
/// 坐标口径：**屏本地点**（左上原点、点单位），合成时先减选区原点再乘 scale，
/// 与 `yilan_core::snip::compose_point` 一致；`kind` 用稳定 slug（如 `rectangle`）。
#[derive(Clone, Debug, serde::Deserialize, Serialize)]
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
    /// 仅贴纸使用：原始 PNG/JPEG 的 data URL（`data:image/...;base64,...`）；其它标注为空串。
    #[serde(default)]
    pub image: String,
    #[serde(default)]
    pub rotation: f64,
    #[serde(default)]
    pub style: StyleDto,
    /// 仅水印使用：九宫格锚点 slug（如 `bottomRight`）。
    #[serde(default)]
    pub anchor: String,
    #[serde(default)]
    pub z: i32,
}

/// 开始一次会话：返回所有屏的几何并挂覆盖层；未授权返回 `permission_denied`。
///
/// `delay_ms` 是延时截图入口：>0 时先挂倒计时 HUD，到点收 HUD 再抓屏（3/5/10s 都用它）。
#[tauri::command]
pub fn snip_begin(
    state: State<'_, Arc<SnipState>>,
    delay_ms: Option<u64>,
    mode: Option<String>,
) -> Result<SnipBeginDto, String> {
    let state = state.inner().clone();
    let delay = delay_ms.unwrap_or(0).min(60_000);
    match state.begin_mode_with_delay(SnipMode::parse(mode.as_deref()), delay) {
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
pub fn snip_capture_begin(
    state: State<'_, Arc<SnipState>>,
    delay_ms: Option<u64>,
    mode: Option<String>,
) -> Result<SnipBeginDto, String> {
    snip_begin(state, delay_ms, mode)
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
        let outcome = state
            .capture_region(&session_id, display_id, region)
            .map_err(|error| error.code().to_string())?;
        notify_snip_captured(state.app(), &outcome.path);
        Ok::<SnipCaptureDto, String>(SnipCaptureDto {
            path: outcome.path.to_string_lossy().into_owned(),
            pixel_w: outcome.pixel_w,
            pixel_h: outcome.pixel_h,
            scale: outcome.scale,
            bytes: outcome.bytes,
        })
    })
    .await
    .map_err(|error| format!("截图任务失败：{error}"))?
}

/// 控件层悬停：取指针下的 AX 控件（白名单角色；无权限/失败/回退窗口层返回 null）。
///
/// 只对命中窗口所属 PID 的 AX 应用元素探测（避免覆盖层自己的置顶窗口挡住命中）。
#[tauri::command]
pub async fn snip_control_at(
    state: State<'_, Arc<SnipState>>,
    session_id: String,
    display_id: u32,
    point: PointDto,
) -> Result<Option<ControlHitDto>, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        use yilan_core::snip::geometry::{Point, Rect};
        use yilan_core::snip::window_hit::{self, ControlCandidate, Target};

        if !permission::accessibility_granted() {
            return Ok(None);
        }
        let (_, display) = state.session_display(Some(&session_id), display_id)?;
        let local_point = Point::new(point.x, point.y);
        if !local_point.x.is_finite()
            || !local_point.y.is_finite()
            || local_point.x < 0.0
            || local_point.y < 0.0
            || local_point.x > display.frame.w
            || local_point.y > display.frame.h
        {
            return Ok(None);
        }
        let candidates = state.overlay_windows(&session_id, display_id)?;
        let screen = Rect::new(0.0, 0.0, display.frame.w, display.frame.h);
        let Some(under) = window_hit::pick_local(&candidates, local_point, screen) else {
            return Ok(None);
        };
        let pid = candidates[under.index].pid;
        let global = (
            display.frame.x + local_point.x,
            display.frame.y + local_point.y,
        );
        let Some(info) = yilan_platform::snip::ax::control_at_point(global, pid) else {
            return Ok(None);
        };
        let display_rect = Rect::new(
            display.frame.x,
            display.frame.y,
            display.frame.w,
            display.frame.h,
        );
        // AX frame 是全局点 → 先裁到屏再转本地点（与窗口候选同坐标系）。
        let Some(local) = window_hit::clip_to_display(
            Rect::new(info.frame.x, info.frame.y, info.frame.w, info.frame.h),
            display_rect,
        ) else {
            return Ok(None);
        };
        let control = ControlCandidate {
            role: info.role,
            title: info.title,
            frame: local,
        };
        let Some(hit) = window_hit::hit_target(
            &candidates,
            local_point,
            screen,
            Some(&control),
            Target::Control,
        ) else {
            return Ok(None);
        };
        if hit.target != Target::Control {
            return Ok(None);
        }
        let Some(control) = hit.control else {
            return Ok(None);
        };
        Ok(Some(ControlHitDto {
            role: control.role,
            title: control.title,
            x: hit.rect.x,
            y: hit.rect.y,
            w: hit.rect.w,
            h: hit.rect.h,
        }))
    })
    .await
    .map_err(|error| format!("控件探测任务失败：{error}"))?
}

/// 多选区抓取：关闭覆盖层后按 `regions` 顺序逐块抓屏 → 竖向拼合 → 走既有提交出口。
///
/// `regions` 为屏本地点矩形（覆盖层视口坐标），至少 2 个、最多 20 个；越界部分先裁到屏内。
/// 间隔 8px 纯白、每张水平居中（见 `snip::multi`）。成功后会话结束；失败不落盘并结束会话。
#[tauri::command]
pub async fn snip_capture_regions(
    state: State<'_, Arc<SnipState>>,
    session_id: Option<String>,
    display_id: u32,
    regions: Vec<RectDto>,
) -> Result<MultiCaptureDto, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        use yilan_core::snip::geometry::Rect as CoreRect;
        use yilan_core::snip::window_hit::clamp_regions;

        let (sid, display) = state.session_display(session_id.as_deref(), display_id)?;
        let local: Vec<SnipRect> = regions
            .iter()
            .map(|rect| SnipRect::new(rect.x, rect.y, rect.w, rect.h))
            .collect();
        let bounds = CoreRect::new(0.0, 0.0, display.frame.w, display.frame.h);
        let core_regions: Vec<CoreRect> = local
            .iter()
            .map(|rect| CoreRect::new(rect.x, rect.y, rect.w, rect.h))
            .collect();
        let normalized = clamp_regions(&core_regions, bounds);
        if normalized.len() < 2 {
            return Err("至少选择 2 个区域".to_string());
        }
        if normalized.len() > super::multi::MAX_MULTI_REGIONS {
            return Err(format!(
                "最多选择 {} 个区域",
                super::multi::MAX_MULTI_REGIONS
            ));
        }
        let local_regions: Vec<SnipRect> = normalized
            .iter()
            .map(|rect| SnipRect::new(rect.x, rect.y, rect.w, rect.h))
            .collect();
        // 覆盖层必须先撤干净再抓屏（与 snip_capture_region 同口径）。
        state.close_overlays_blocking();
        std::thread::sleep(std::time::Duration::from_millis(60));
        let snip = crate::settings::SettingsStore::new().current().snip;
        let history = crate::snip::history_store::store();
        let outcome = super::multi::capture_and_commit(
            &display,
            &local_regions,
            |global| {
                yilan_platform::snip::capture_region(display.id, &global)
                    .map_err(|error| error.to_string())
            },
            &snip,
            None,
            export::now_ms(),
            state.port.as_ref(),
            history.as_ref(),
        );
        match outcome {
            Ok(outcome) => {
                if outcome.saved {
                    notify_snip_captured(state.app(), &outcome.path);
                }
                // 事件只带包围盒（诊断用）；真正输出是竖向拼合画布。
                let mut min_x = f64::INFINITY;
                let mut min_y = f64::INFINITY;
                let mut max_x = f64::NEG_INFINITY;
                let mut max_y = f64::NEG_INFINITY;
                for region in &local_regions {
                    min_x = min_x.min(display.frame.x + region.x);
                    min_y = min_y.min(display.frame.y + region.y);
                    max_x = max_x.max(display.frame.x + region.x + region.w);
                    max_y = max_y.max(display.frame.y + region.y + region.h);
                }
                let union = SnipRect::new(min_x, min_y, max_x - min_x, max_y - min_y);
                let path = outcome.saved.then_some(outcome.path.as_path());
                state.finish_commit(
                    &sid,
                    display_id,
                    union,
                    outcome.pixel_w,
                    outcome.pixel_h,
                    path,
                );
                Ok(MultiCaptureDto {
                    path: if outcome.saved {
                        outcome.path.to_string_lossy().into_owned()
                    } else {
                        String::new()
                    },
                    pixel_w: outcome.pixel_w,
                    pixel_h: outcome.pixel_h,
                    scale: outcome.scale,
                    bytes: outcome.bytes,
                    regions: outcome.regions,
                    gap_px: outcome.gap_px,
                    saved: outcome.saved,
                })
            }
            Err(error) => {
                state.fail_session(
                    &sid,
                    &yilan_platform::snip::CaptureError::Failed(error.clone()),
                );
                Err(error)
            }
        }
    })
    .await
    .map_err(|error| format!("多选区抓取任务失败：{error}"))?
}

/// 滚动截图结果（覆盖层卡片显示「已拼接 N 段 / 高度 H px」）。
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScrollCaptureDto {
    pub segments: usize,
    pub pixel_w: u32,
    pub pixel_h: u32,
    /// 输出高度（点）。
    pub height_pt: f64,
    pub path: String,
    pub bytes: usize,
    /// no_scroll / no_change / jump / too_small / full / cancelled。
    pub reason: String,
    pub message: String,
    /// 三态：success / partial / failed（覆盖层状态条上色用）。
    pub status: String,
    /// 拼接后的像素高度。
    pub stitched_height: u32,
    /// 本次运行的滚动模式：auto / manual / up。
    pub mode: String,
    pub max_height: u32,
    pub log: Vec<String>,
}

/// 滚动截图：逐段抓取选区 + 自动发滚轮 + 拼接 → 剪贴板 + 落盘。
///
/// 覆盖层侧在调用前会把自己变成透明内容（窗口保留），本命令负责鼠标穿透、
/// 抓取节奏与停止判定；Esc 走 `snip_scroll_stop`。
#[tauri::command]
pub async fn snip_scroll_capture(
    state: State<'_, Arc<SnipState>>,
    session_id: String,
    display_id: u32,
    rect: RectDto,
) -> Result<ScrollCaptureDto, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let (display, _backdrop) = state
            .commit_target(&session_id, display_id)
            .map_err(|error| error.code().to_string())?;
        let global = SnipRect::new(
            display.frame.x + rect.x,
            display.frame.y + rect.y,
            rect.w,
            rect.h,
        );
        let snip = crate::settings::SettingsStore::new().current().snip;
        let options = scroll::ScrollOptions {
            mode: yilan_core::snip::scroll::ScrollMode::parse(&snip.scroll_mode)
                .unwrap_or(yilan_core::snip::scroll::ScrollMode::Auto),
            max_height: yilan_core::snip::scroll::clamp_max_height(snip.scroll_max_height),
        };
        let outcome = scroll::capture(
            Some(state.app()),
            &display,
            global,
            state.port.as_ref(),
            &options,
        )?;
        notify_snip_captured(state.app(), &outcome.path);
        Ok::<ScrollCaptureDto, String>(ScrollCaptureDto {
            segments: outcome.segments,
            pixel_w: outcome.pixel_w,
            pixel_h: outcome.pixel_h,
            height_pt: outcome.height_pt,
            path: outcome.path.to_string_lossy().into_owned(),
            bytes: outcome.bytes,
            reason: outcome.reason.to_string(),
            message: outcome.message,
            status: outcome.status.as_str().to_string(),
            stitched_height: outcome.pixel_h,
            mode: options.mode.as_str().to_string(),
            max_height: options.max_height,
            log: outcome.log,
        })
    })
    .await
    .map_err(|error| format!("滚动截图任务失败：{error}"))?
}

/// Esc：请求停止滚动截图（保留已抓到的段，照常落盘）。
#[tauri::command]
pub fn snip_scroll_stop() -> bool {
    scroll::request_stop();
    true
}

/// Enter：手动模式完成滚动截图（保留并保存已拼段，status=success）。
#[tauri::command]
pub fn snip_scroll_finish() -> bool {
    scroll::request_finish();
    true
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
        accessibility: permission::accessibility_granted(),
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

/// 覆盖层启动载荷：该屏整屏截图（data URL）+ 窗口候选（悬停 / 点选 / Tab 循环用）。
///
/// 选 data URL 而不是临时文件路径：无需给 asset 协议开临时目录作用域；
/// 单屏 2x PNG 约 1.4MB（base64 约 1.9MB），一次 IPC 可以接受。
#[tauri::command]
pub fn snip_overlay_backdrop(
    state: State<'_, Arc<SnipState>>,
    session_id: String,
    display_id: u32,
) -> Result<OverlayBackdropDto, String> {
    let png = state.backdrop_png(&session_id, display_id)?;
    let windows = state.overlay_windows(&session_id, display_id)?;
    Ok(OverlayBackdropDto {
        image: format!("data:image/png;base64,{}", base64::encode(&png)),
        windows: windows
            .into_iter()
            .map(|window| WindowViewDto {
                id: window.id,
                x: window.frame.x,
                y: window.frame.y,
                w: window.frame.w,
                h: window.frame.h,
                owner: window.owner,
                title: window.title,
                layer: window.layer,
                dock: window.layer == yilan_core::snip::window_hit::DOCK_LAYER,
            })
            .collect(),
    })
}

/// 确认：合成 → 落盘 → 复制 → 关覆盖层。
///
/// `crop_png_base64` 是覆盖层 canvas 按 scale 压平的整张选区 PNG（含标注）。
/// 有它就直接用（所见即所得，不依赖 Rust 侧合成）；没有就退回「整屏背景裁选区」。
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn snip_commit(
    state: State<'_, Arc<SnipState>>,
    session_id: String,
    display_id: u32,
    rect: RectDto,
    annotations: Vec<AnnotationDto>,
    crop_png_base64: Option<String>,
    // 覆盖层可选更佳输出预设（缺省走设置 `snip.outputPreset`）。
    preset: Option<String>,
    // M16.1：仅复制动作（显式）。缺省/false = 默认确认（保存 + 复制 + 历史 + 关窗），行为不变。
    copy_only: Option<bool>,
    // M24 D8：⌘⇧S 另存为 —— 覆盖快速保存目录；缺省/null 走设置里的保存目录。
    save_as_dir: Option<String>,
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
            preset.as_deref(),
            copy_only.unwrap_or(false),
            save_as_dir.as_deref(),
        )
    })
    .await
    .map_err(|error| format!("确认截图任务失败：{error}"))?
}

/// M24 D8：⌘⇧S 另存为的保存位置选择（NSOpenPanel，需主线程）；取消返回 `None`，不产生文件。
#[tauri::command]
pub fn snip_pick_save_directory(app: AppHandle) -> Result<Option<String>, String> {
    let run = || yilan_platform::dialog::pick_directory("选择保存位置");
    if yilan_platform::dialog::is_main_thread() {
        return run();
    }
    let (sender, receiver) = std::sync::mpsc::channel();
    app.run_on_main_thread(move || {
        let _ = sender.send(run());
    })
    .map_err(|error| format!("无法打开保存位置选择器：{error}"))?;
    receiver
        .recv()
        .map_err(|_| "保存位置选择器未返回结果".to_string())?
}

/// 取色后把色值写入剪贴板；覆盖层保持打开（用户可连续取色）。
#[tauri::command]
pub fn snip_overlay_copy_text(
    state: State<'_, Arc<SnipState>>,
    text: String,
) -> Result<(), String> {
    let state = state.inner().clone();
    state.copy_text(&text)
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

#[allow(clippy::too_many_arguments)]
fn commit_blocking(
    state: &Arc<SnipState>,
    session_id: &str,
    display_id: u32,
    rect: SnipRect,
    annotations: &[AnnotationDto],
    flattened: Option<Vec<u8>>,
    preset: Option<&str>,
    copy_only: bool,
    save_as_dir: Option<&str>,
) -> Result<SnipCommitDto, String> {
    let (display, backdrop) = state
        .commit_target(session_id, display_id)
        .map_err(|error| error.code().to_string())?;
    let mut snip = crate::settings::SettingsStore::new().current().snip;
    // M24 D8：另存为 —— 目录用所选目录（不受快速保存路径设置限制），且总是落盘 + 复制 + 写历史。
    commit_flow::apply_save_as_dir(&mut snip, save_as_dir);
    let plan = commit_flow::plan_commit(copy_only, &snip);
    // M16.4：已落盘且开启 showQuickActions 时覆盖层保持打开，由前端显示快速动作条
    // （Esc / 关闭再走 snip_cancel）。未开启 = 旧行为逐字节不变。
    let keep_open = plan.save_file && snip.after_capture.show_quick_actions;
    // 落盘路径（未开快速动作条）：与既有行为一致，确认后立刻撤掉覆盖层。
    // 仅复制且不落盘：等剪贴板写入成功再关窗；失败时覆盖层保留，用户可重试。
    if plan.save_file && !keep_open {
        state.close_overlays();
    }
    let scale = display.scale();
    // 覆盖层 canvas 已按 scale 压平（所见即所得）；没有就由 export::compose_png 烧标注。
    let png = match flattened {
        Some(bytes) => bytes,
        None => export::compose_png(&backdrop, rect, &to_core_annotations(annotations), scale)?,
    };
    // 历史原图：同一选区、不烧标注的裁切（失败只跳过历史，不影响保存）；仅复制不落盘时跳过合成。
    let original_png = if plan.save_file {
        export::compose_png(&backdrop, rect, &[], scale)
            .map_err(|error| eprintln!("yilan: 历史原图合成失败：{error}"))
            .ok()
    } else {
        None
    };
    let timestamp = export::now_ms();
    let history = crate::snip::history_store::store();
    let commit = commit_flow::finalize_commit(
        &png,
        original_png.as_deref(),
        scale,
        &snip,
        preset,
        timestamp,
        state.port.as_ref(),
        history.as_ref(),
        annotations,
        rect,
        display_id,
        copy_only,
    )?;
    let global = SnipRect::new(
        display.frame.x + rect.x,
        display.frame.y + rect.y,
        rect.w,
        rect.h,
    );
    // 快速动作条停留期间保留会话与覆盖层；前端关闭时调 snip_cancel 收尾。
    if !keep_open {
        state.finish_commit(
            session_id,
            display_id,
            global,
            commit.pixel_w,
            commit.pixel_h,
            commit
                .exported
                .as_ref()
                .map(|exported| exported.path.as_path()),
        );
    }
    match commit.exported {
        Some(exported) => {
            // 保存 + 历史都成功后投递：失败路径（上面的 `?`）不会走到这里。
            notify_snip_captured(state.app(), &exported.path);
            Ok(SnipCommitDto {
                path: exported.path.to_string_lossy().into_owned(),
                pixel_w: exported.pixel_w,
                pixel_h: exported.pixel_h,
                scale: exported.scale,
                bytes: exported.bytes,
                annotations: annotations.len(),
                saved: true,
                quick_actions: keep_open,
            })
        }
        None => Ok(SnipCommitDto {
            path: String::new(),
            pixel_w: commit.pixel_w,
            pixel_h: commit.pixel_h,
            scale: commit.scale,
            bytes: commit.copied_bytes,
            annotations: annotations.len(),
            saved: false,
            quick_actions: false,
        }),
    }
}

/// 截图完成通知文案（纯函数，便于单测）。
fn snip_captured_notice(path: &std::path::Path) -> (&'static str, String) {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .unwrap_or("截图");
    ("截图完成", format!("已保存 {name}"))
}

/// 截图成功落盘后投递 `snipCaptured`（默认关闭）：偏好合并 / 三通道计划 / 节流复用通知层。
pub(crate) fn notify_snip_captured(app: &AppHandle, path: &std::path::Path) {
    let (title, body) = snip_captured_notice(path);
    let _ = crate::notify::deliver::deliver_event(
        app,
        yilan_core::settings2::notify::NotificationEvent::SnipCaptured,
        "done",
        title,
        &body,
    );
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
                feather: dto.style.feather,
                opacity: dto.style.opacity,
                arrow_style: yilan_core::snip::ArrowStyle::from_slug(&dto.style.arrow_style)
                    .unwrap_or_default(),
                smooth: dto.style.smooth,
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
                image: base64::decode(&dto.image).unwrap_or_default(),
                rotation: dto.rotation,
                style,
                anchor: yilan_core::snip::WatermarkAnchor::from_slug(&dto.anchor)
                    .unwrap_or_default(),
                z: dto.z,
            })
        })
        .collect()
}

// ---------------------------------------------------------------------------
// M11.6 / M11.7 / OCR UI 接线：区域压平复用、OCR 结果、贴图结果、上传出口
// ---------------------------------------------------------------------------

/// 像素矩形（OCR 块 / 隐私候选；左上原点，与压平后 PNG 像素对齐）。
#[derive(Clone, Copy, Debug, Serialize)]
pub struct OcrPixelDto {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

impl From<yilan_core::ocr::PixelRect> for OcrPixelDto {
    fn from(pixel: yilan_core::ocr::PixelRect) -> Self {
        Self {
            x: pixel.x,
            y: pixel.y,
            w: pixel.w,
            h: pixel.h,
        }
    }
}

/// OCR 文本块（前端结果面板逐块展示 / 复制）。
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrBlockDto {
    pub text: String,
    pub confidence: f32,
    pub line: u32,
    pub pixel: OcrPixelDto,
}

/// 隐私打码候选（手机号 / 邮箱 / 身份证 / 银行卡；块级框）。
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrCandidateDto {
    pub category: String,
    pub text: String,
    pub block_index: usize,
    pub pixel: OcrPixelDto,
}

/// 一次 OCR 的完整结果：宽高 + 纯文本 + 文本块 + 隐私候选。
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrResultDto {
    pub width: u32,
    pub height: u32,
    pub text: String,
    pub blocks: Vec<OcrBlockDto>,
    pub candidates: Vec<OcrCandidateDto>,
    /// 条码 / 二维码载荷（不识别时为空列表；旧调用方忽略新字段即可）。
    pub barcodes: Vec<OcrBarcodeDto>,
}

/// 条码 / 二维码结果（前端「可复制 URL」）。
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OcrBarcodeDto {
    pub payload: String,
    pub symbology: String,
}

/// `snip_ocr` 的可选入参：缺省 = 旧行为（默认语言 / 1x / 非单行）。
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrOptionsDto {
    #[serde(default)]
    pub languages: Option<Vec<String>>,
    #[serde(default)]
    pub scale: Option<u32>,
    #[serde(default)]
    pub single_line: Option<bool>,
}

impl From<OcrOptionsDto> for yilan_core::ocr::OcrOptions {
    fn from(dto: OcrOptionsDto) -> Self {
        Self {
            languages: dto.languages,
            scale: dto.scale,
            single_line: dto.single_line,
        }
    }
}

/// 上传 / 复制链接结果。
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UploadResultDto {
    pub url: Option<String>,
    pub copied: String,
    pub format: String,
    pub path: String,
}

/// 选区压平结果（送入 OCR / 贴图 / 上传前的公共一步）。
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
struct FlattenedRegion {
    png: Vec<u8>,
    /// 选区左上角的全局 CG 点（贴图落点）。
    global_x: f64,
    global_y: f64,
    /// 该屏的像素缩放（输出预设 / 剪贴板预算口径）。
    scale: f64,
}

/// 有前端压平 PNG（所见即所得）就直接用；否则用整屏底图 + 标注在 Rust 侧合成。
fn flatten_region(
    state: &Arc<SnipState>,
    session_id: &str,
    display_id: u32,
    rect: RectDto,
    annotations: &[AnnotationDto],
    crop_png_base64: Option<&str>,
) -> Result<FlattenedRegion, String> {
    let (display, backdrop) = state
        .commit_target(session_id, display_id)
        .map_err(|error| error.code().to_string())?;
    let region = SnipRect::new(rect.x, rect.y, rect.w, rect.h);
    let png = match crop_png_base64 {
        Some(text) if !text.trim().is_empty() => base64::decode(text)?,
        _ => export::compose_png(
            &backdrop,
            region,
            &to_core_annotations(annotations),
            display.scale(),
        )?,
    };
    Ok(FlattenedRegion {
        png,
        global_x: display.frame.x + rect.x,
        global_y: display.frame.y + rect.y,
        scale: display.scale(),
    })
}

/// 覆盖层 ⌘O / OCR 热键：对当前选区（或整屏）跑本地 Vision 识别。
/// 入参 `crop_png_base64` 是覆盖层 canvas 压平的选区（含标注 / 马赛克）；
/// 没给就按选区从整屏底图合成，保证 OCR 与落盘所见一致。
/// 返回：文本块（阅读顺序）+ 隐私候选（块级像素框，前端可直接打码）。
#[tauri::command]
pub async fn snip_ocr(
    state: State<'_, Arc<SnipState>>,
    session_id: String,
    display_id: u32,
    rect: RectDto,
    annotations: Option<Vec<AnnotationDto>>,
    crop_png_base64: Option<String>,
    options: Option<OcrOptionsDto>,
) -> Result<OcrResultDto, String> {
    let state = state.inner().clone();
    let options = yilan_core::ocr::OcrOptions::from(options.unwrap_or_default());
    tauri::async_runtime::spawn_blocking(move || {
        let flattened = flatten_region(
            &state,
            &session_id,
            display_id,
            rect,
            &annotations.unwrap_or_default(),
            crop_png_base64.as_deref(),
        )?;
        let bitmap = yilan_platform::snip::compose::Bitmap::from_png(&flattened.png)
            .map_err(|error| error.message())?;
        let output = yilan_platform::ocr::recognize_rgba_with(
            bitmap.rgba(),
            bitmap.width(),
            bitmap.height(),
            &options,
        )
        .map_err(|error| error.to_string())?;
        let candidates = output.privacy_candidates();
        Ok::<OcrResultDto, String>(OcrResultDto {
            width: output.width,
            height: output.height,
            text: output.text,
            blocks: output
                .blocks
                .iter()
                .map(|block| OcrBlockDto {
                    text: block.text.clone(),
                    confidence: block.confidence,
                    line: block.line,
                    pixel: OcrPixelDto::from(block.pixel),
                })
                .collect(),
            candidates: candidates
                .iter()
                .map(|candidate| OcrCandidateDto {
                    category: candidate.category.as_str().to_string(),
                    text: candidate.text.clone(),
                    block_index: candidate.block_index,
                    pixel: OcrPixelDto::from(candidate.pixel),
                })
                .collect(),
            barcodes: output
                .barcodes
                .iter()
                .map(|barcode| OcrBarcodeDto {
                    payload: barcode.payload.clone(),
                    symbology: barcode.symbology.clone(),
                })
                .collect(),
        })
    })
    .await
    .map_err(|error| format!("OCR 任务失败：{error}"))?
}

/// OCR 结果面板「贴图结果」：把当前选区（含标注）压平后按选区原位贴到屏幕上。
/// 贴图 source_text 保存 OCR 文本（供后续复制来源）。
#[tauri::command]
pub async fn snip_pin_from_selection(
    state: State<'_, Arc<SnipState>>,
    session_id: String,
    display_id: u32,
    rect: RectDto,
    annotations: Option<Vec<AnnotationDto>>,
    crop_png_base64: Option<String>,
    source_text: Option<String>,
) -> Result<u64, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let flattened = flatten_region(
            &state,
            &session_id,
            display_id,
            rect,
            &annotations.unwrap_or_default(),
            crop_png_base64.as_deref(),
        )?;
        #[cfg(target_os = "macos")]
        {
            state
                .pin_create(super::pin_window::PinRequest {
                    bytes: flattened.png,
                    x: Some(flattened.global_x),
                    y: Some(flattened.global_y),
                    source_text,
                    group: None,
                    id: None,
                    frame: None,
                    scale: None,
                    alpha: None,
                    rotated: None,
                    click_through: None,
                    hidden: None,
                    content: yilan_core::snip::PinContent::Image,
                })
                .map_err(|error| format!("贴图失败：{error}"))
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (state, flattened, source_text);
            Err("贴图窗仅支持 macOS".to_string())
        }
    })
    .await
    .map_err(|error| format!("贴图任务失败：{error}"))?
}

/// 上传出口（M11.7）：`path`（已有图片）或覆盖层选区二选一。
/// 选区路径按当前设置（输出预设 / 格式 / 命名模板 / 快速保存目录）落盘，再跑 `<config_dir>/yilan/upload.json` 脚本；
/// 成功后按 format（url / markdown / path，默认取配置）写剪贴板，失败返回中文错误。
#[tauri::command]
// Tauri 命令的参数签名就是 IPC 契约，参数多于此阈值是正常形态。
#[allow(clippy::too_many_arguments)]
pub async fn snip_upload(
    state: State<'_, Arc<SnipState>>,
    path: Option<String>,
    format: Option<String>,
    session_id: Option<String>,
    display_id: Option<u32>,
    rect: Option<RectDto>,
    annotations: Option<Vec<AnnotationDto>>,
    crop_png_base64: Option<String>,
) -> Result<UploadResultDto, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let image_path = match (path, session_id) {
            (Some(path), None) => std::path::PathBuf::from(path),
            (_, Some(session_id)) => {
                let display_id = display_id.ok_or_else(|| "缺少 display_id".to_string())?;
                let rect = rect.ok_or_else(|| "缺少选区".to_string())?;
                let flattened = flatten_region(
                    &state,
                    &session_id,
                    display_id,
                    rect,
                    &annotations.unwrap_or_default(),
                    crop_png_base64.as_deref(),
                )?;
                let snip = crate::settings::SettingsStore::new().current().snip;
                export::save_selection_output(
                    &flattened.png,
                    flattened.scale,
                    &snip,
                    None,
                    export::now_ms(),
                    None,
                )?
                .path
            }
            (None, None) => return Err("缺少要上传的图片路径或选区".to_string()),
        };
        let result = upload::deliver(state.port.as_ref(), &image_path, format.as_deref())?;
        Ok::<UploadResultDto, String>(UploadResultDto {
            url: result.url,
            copied: result.copied,
            format: result.format.to_string(),
            path: result.path,
        })
    })
    .await
    .map_err(|error| format!("上传任务失败：{error}"))?
}

#[cfg(test)]
mod tests {
    use super::{
        snip_captured_notice, to_core_annotations, AnnotationDto, OcrBarcodeDto, OcrOptionsDto,
        OcrResultDto,
    };

    #[test]
    fn snip_captured_notice_uses_file_name_and_falls_back() {
        let (title, body) = snip_captured_notice(std::path::Path::new("/tmp/Yilan_20261217.png"));
        assert_eq!(title, "截图完成");
        assert_eq!(body, "已保存 Yilan_20261217.png");
        let (_, fallback) = snip_captured_notice(std::path::Path::new("/"));
        assert_eq!(fallback, "已保存 截图");
    }

    #[test]
    fn annotation_dto_maps_magnify_and_old_json_uses_defaults() {
        // 旧 JSON（无新字段）仍按默认样式解析。
        let old: AnnotationDto = serde_json::from_str(
            r##"{"kind":"rectangle","start":{"x":1,"y":2},"end":{"x":3,"y":4}}"##,
        )
        .unwrap();
        assert_eq!(old.style.line_width, 3.0);
        assert_eq!(old.style.color, "#FF3B30");
        assert_eq!(old.style.arrow_style, "standard");
        assert!(!old.style.smooth);
        let dto: AnnotationDto = serde_json::from_str(
            r##"{"kind":"magnify","start":{"x":10,"y":20},"end":{"x":110,"y":120},"style":{"color":"#0A84FF","lineWidth":4,"arrowStyle":"double","smooth":false},"z":2}"##,
        )
        .unwrap();
        let mapped = to_core_annotations(&[dto]);
        assert_eq!(mapped.len(), 1);
        assert_eq!(mapped[0].kind, yilan_core::snip::AnnotationKind::Magnify);
        assert_eq!(mapped[0].style.color.hex(), "#0A84FF");
        assert_eq!(mapped[0].style.line_width, 4.0);
        assert_eq!(
            mapped[0].style.arrow_style,
            yilan_core::snip::ArrowStyle::Double
        );
        assert!(!mapped[0].style.smooth);
        assert!(!mapped[0].is_degenerate());
    }

    #[test]
    fn annotation_dto_maps_bubble_sticker_and_eraser_with_image() {
        let old: AnnotationDto = serde_json::from_str(
            r##"{"kind":"bubble","start":{"x":0,"y":0},"end":{"x":100,"y":60},"text":"hi","z":1}"##,
        )
        .unwrap();
        assert!(old.image.is_empty(), "旧 JSON 无 image 走默认空串");
        let mapped = to_core_annotations(&[old]);
        assert_eq!(
            mapped[0].kind,
            yilan_core::snip::AnnotationKind::SpeechBubble
        );
        assert_eq!(mapped[0].text, "hi");
        assert!(mapped[0].image.is_empty());
        assert!(!mapped[0].is_degenerate());

        // 1×1 透明 PNG 的 data URL：映射后解出原始字节。
        let png = yilan_platform::snip::compose::Bitmap::new(
            1,
            1,
            yilan_core::snip::annotation::Rgba::new(0, 0, 0, 0),
        )
        .to_png()
        .unwrap();
        let data_url = format!("data:image/png;base64,{}", super::base64::encode(&png));
        let dto: AnnotationDto = serde_json::from_value(serde_json::json!({
            "kind": "sticker",
            "start": {"x": 10, "y": 10},
            "end": {"x": 60, "y": 60},
            "image": data_url,
            "z": 2
        }))
        .unwrap();
        let mapped = to_core_annotations(&[dto]);
        assert_eq!(mapped[0].kind, yilan_core::snip::AnnotationKind::Sticker);
        assert_eq!(mapped[0].image, png);
        assert!(!mapped[0].is_degenerate());

        let eraser: AnnotationDto = serde_json::from_str(
            r##"{"kind":"eraser","start":{"x":0,"y":0},"end":{"x":40,"y":0},"points":[{"x":0,"y":0},{"x":40,"y":0}],"style":{"color":"#123456"},"z":3}"##,
        )
        .unwrap();
        let mapped = to_core_annotations(&[eraser]);
        assert_eq!(mapped[0].kind, yilan_core::snip::AnnotationKind::Eraser);
        assert_eq!(mapped[0].style.color.hex(), "#123456");
        assert!(!mapped[0].is_degenerate());
    }

    #[test]
    fn ocr_options_dto_defaults_match_legacy_and_map_to_core() {
        let missing: OcrOptionsDto = serde_json::from_str("{}").unwrap();
        let core = yilan_core::ocr::OcrOptions::from(missing);
        assert_eq!(
            core.effective().unwrap(),
            yilan_core::ocr::EffectiveOcrOptions::default()
        );

        let dto: OcrOptionsDto =
            serde_json::from_str(r#"{"languages":["ja-JP"],"scale":2,"singleLine":true}"#).unwrap();
        let effective = yilan_core::ocr::OcrOptions::from(dto).effective().unwrap();
        assert_eq!(effective.languages, ["ja-JP"]);
        assert_eq!(effective.scale, 2);
        assert!(effective.single_line);

        // 非法倍率由 core 校验，命令层把它映射为 Err 字符串。
        let bad: OcrOptionsDto = serde_json::from_str(r#"{"scale":4}"#).unwrap();
        let error = yilan_core::ocr::OcrOptions::from(bad)
            .effective()
            .unwrap_err();
        assert!(matches!(error, yilan_core::ocr::OcrError::InvalidOption(_)));
    }

    #[test]
    fn ocr_result_dto_keeps_old_fields_and_adds_barcodes() {
        let dto = OcrResultDto {
            width: 10,
            height: 20,
            text: "hi".to_string(),
            blocks: Vec::new(),
            candidates: Vec::new(),
            barcodes: vec![OcrBarcodeDto {
                payload: "https://example.com".to_string(),
                symbology: "VNBarcodeSymbologyQR".to_string(),
            }],
        };
        let value = serde_json::to_value(dto).unwrap();
        for key in [
            "width",
            "height",
            "text",
            "blocks",
            "candidates",
            "barcodes",
        ] {
            assert!(value.get(key).is_some(), "缺字段 {key}: {value}");
        }
        assert_eq!(value["barcodes"][0]["payload"], "https://example.com");
        assert_eq!(value["barcodes"][0]["symbology"], "VNBarcodeSymbologyQR");
        assert!(value["barcodes"][0].get("payloadStringValue").is_none());
    }
}
