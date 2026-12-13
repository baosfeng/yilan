//! 截图会话编排：平台能力（yilan-platform::snip）之上的一次「框选 → 保存/复制」。
//!
//! 覆盖层是原生 NSPanel（见 `overlay.rs`），不走 Tauri 窗口；标注合成下一轮做。

pub mod commands;
pub mod export;
pub mod hotkey;
#[cfg(target_os = "macos")]
mod overlay;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use yilan_platform::clipboard::ClipboardPort;
use yilan_platform::snip::{
    capture_region, list_displays, list_windows, permission, CaptureError, DisplayInfo, SnipRect,
    WindowInfo,
};

/// 会话状态广播事件（前端只展示，不参与决策）。
pub const UPDATED_EVENT: &str = "yilan://snip-updated";

/// 会话阶段。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Capturing,
    Editing,
    Done,
    Cancelled,
}

impl Phase {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Capturing => "capturing",
            Self::Editing => "editing",
            Self::Done => "done",
            Self::Cancelled => "cancelled",
        }
    }
}

/// 一次进行中的会话：屏幕几何 + 覆盖层创建前取好的窗口列表。
pub struct Session {
    pub id: String,
    pub phase: Phase,
    pub displays: Vec<DisplayInfo>,
    /// 覆盖层创建前取的窗口列表；窗口悬停高亮（下一轮）用，本轮只取不读。
    #[allow(dead_code)]
    pub windows: Vec<WindowInfo>,
}

/// 事件载荷：字段与 M6 契约 §4 对齐，事件名按本轮任务书为 `yilan://snip-updated`。
#[derive(Clone, Debug, Serialize)]
pub struct SnipEvent {
    pub session_id: String,
    pub phase: &'static str,
    pub permission: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_id: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selection: Option<RectDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pixel_w: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pixel_h: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// 全局点矩形（IPC / 事件用）。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, serde::Deserialize)]
pub struct RectDto {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl From<SnipRect> for RectDto {
    fn from(rect: SnipRect) -> Self {
        Self {
            x: rect.x,
            y: rect.y,
            w: rect.w,
            h: rect.h,
        }
    }
}

/// 抓屏成功后的出口信息。
#[derive(Clone, Debug)]
pub struct CaptureOutcome {
    pub path: std::path::PathBuf,
    pub pixel_w: u32,
    pub pixel_h: u32,
    pub scale: f64,
    pub bytes: usize,
}

/// 会话共享状态（commands / hotkey / overlay 三方共用）。
pub struct SnipState {
    app: AppHandle,
    port: Arc<dyn ClipboardPort>,
    inner: Mutex<Option<Session>>,
    serial: AtomicU64,
}

impl SnipState {
    pub fn new(app: AppHandle, port: Arc<dyn ClipboardPort>) -> Arc<Self> {
        Arc::new(Self {
            app,
            port,
            inner: Mutex::new(None),
            serial: AtomicU64::new(0),
        })
    }

    pub fn app(&self) -> &AppHandle {
        &self.app
    }

    pub fn permission_granted(&self) -> bool {
        permission::screen_recording_granted()
    }

    /// 当前会话 id（无会话为 None）。
    pub fn session_id(&self) -> Option<String> {
        self.inner
            .lock()
            .ok()?
            .as_ref()
            .map(|session| session.id.clone())
    }

    /// 开始一次会话：取屏幕 + 窗口列表（在覆盖层创建之前），再挂覆盖层。
    pub fn begin(self: &Arc<Self>) -> Result<(String, Vec<DisplayInfo>), CaptureError> {
        if !self.permission_granted() {
            // 未授权：给路径，不崩；深链由前端/热键路径决定是否打开。
            self.emit(
                String::new(),
                Phase::Cancelled,
                Some("permission_denied".to_string()),
                None,
                None,
            );
            return Err(CaptureError::PermissionDenied);
        }
        let displays = list_displays();
        if displays.is_empty() {
            self.emit(
                String::new(),
                Phase::Cancelled,
                Some("no_displays".to_string()),
                None,
                None,
            );
            return Err(CaptureError::NoDisplays);
        }
        // 契约 §1.4：窗口列表必须在覆盖层创建之前取，否则会把自己算进去。
        let windows = list_windows();
        let id = self.next_session_id();
        let session = Session {
            id: id.clone(),
            phase: Phase::Capturing,
            displays: displays.clone(),
            windows,
        };
        if let Ok(mut slot) = self.inner.lock() {
            *slot = Some(session);
        }
        self.emit(id.clone(), Phase::Capturing, None, None, None);
        self.present_overlays(displays.clone());
        // 覆盖层上屏后进入 editing（本轮还没有标注工具条，但阶段口径先对齐契约）。
        if let Ok(mut slot) = self.inner.lock() {
            if let Some(session) = slot.as_mut() {
                session.phase = Phase::Editing;
            }
        }
        Ok((id, displays))
    }

    /// 抓取指定屏幕上的区域 → 直接保存 PNG + 复制到剪贴板（标注留空）。
    pub fn capture_region(
        &self,
        session_id: &str,
        display_id: u32,
        rect: SnipRect,
    ) -> Result<CaptureOutcome, CaptureError> {
        let (displays, scale) = {
            let guard = self
                .inner
                .lock()
                .map_err(|_| CaptureError::Failed("会话状态锁失效".to_string()))?;
            let session = guard
                .as_ref()
                .ok_or_else(|| CaptureError::Failed("没有进行中的截图会话".to_string()))?;
            if session.id != session_id {
                return Err(CaptureError::Failed("截图会话已失效".to_string()));
            }
            let display = session
                .displays
                .iter()
                .find(|display| display.id == display_id)
                .ok_or(CaptureError::DisplayUnavailable(display_id))?;
            (session.displays.clone(), display.scale())
        };
        let _ = displays;
        // 覆盖层必须先撤干净，否则会被 screencapture 截进去；留一帧给窗口服务器重绘。
        self.close_overlays_blocking();
        std::thread::sleep(std::time::Duration::from_millis(60));
        let image = capture_region(display_id, &rect)?;
        let dir = export::quick_save_dir()
            .ok_or_else(|| CaptureError::Failed("找不到用户图片目录".to_string()))?;
        let path =
            export::save_png(&dir, export::now_ms(), &image.png).map_err(CaptureError::Failed)?;
        if let Err(error) = self.port.write_image(&image.png, export::PNG_UTI) {
            eprintln!("yilan: 截图复制到剪贴板失败 {error}");
        }
        let outcome = CaptureOutcome {
            path,
            pixel_w: image.pixel_w,
            pixel_h: image.pixel_h,
            scale,
            bytes: image.png.len(),
        };
        self.finish(Phase::Done, Some(session_id.to_string()));
        self.emit(
            session_id.to_string(),
            Phase::Done,
            None,
            Some((display_id, rect, outcome.pixel_w, outcome.pixel_h)),
            Some(outcome.path.to_string_lossy().into_owned()),
        );
        Ok(outcome)
    }

    /// 取消会话（只改状态 + 发事件，不碰窗口）。
    pub fn cancel_session(&self, session_id: Option<&str>) -> bool {
        let id = {
            let Ok(mut slot) = self.inner.lock() else {
                return false;
            };
            match slot.as_mut() {
                Some(session) if session_id.is_none_or(|id| id == session.id) => {
                    let id = session.id.clone();
                    *slot = None;
                    id
                }
                _ => return false,
            }
        };
        self.emit(id, Phase::Cancelled, None, None, None);
        true
    }

    /// 抓屏失败：结束会话并广播原因。
    pub fn fail_session(&self, session_id: &str, error: &CaptureError) {
        {
            let Ok(mut slot) = self.inner.lock() else {
                return;
            };
            if slot
                .as_ref()
                .is_some_and(|session| session.id == session_id)
            {
                *slot = None;
            }
        }
        self.emit(
            session_id.to_string(),
            Phase::Cancelled,
            Some(format!("{}: {error}", error.code())),
            None,
            None,
        );
    }

    fn finish(&self, phase: Phase, session_id: Option<String>) {
        if let Ok(mut slot) = self.inner.lock() {
            if let Some(session) = slot.as_mut() {
                if session_id.is_none_or(|id| id == session.id) {
                    session.phase = phase;
                }
            }
            *slot = None;
        }
    }

    fn next_session_id(&self) -> String {
        let serial = self.serial.fetch_add(1, Ordering::Relaxed);
        let ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_millis())
            .unwrap_or_default();
        format!("snip-{ms}-{serial}")
    }

    fn emit(
        &self,
        session_id: String,
        phase: Phase,
        reason: Option<String>,
        selection: Option<(u32, SnipRect, u32, u32)>,
        path: Option<String>,
    ) {
        let (display_id, rect, pixel_w, pixel_h) = match selection {
            Some((display_id, rect, pixel_w, pixel_h)) => (
                Some(display_id),
                Some(RectDto::from(rect)),
                Some(pixel_w),
                Some(pixel_h),
            ),
            None => (None, None, None, None),
        };
        let event = SnipEvent {
            session_id,
            phase: phase.as_str(),
            permission: self.permission_granted(),
            display_id,
            selection: rect,
            path,
            pixel_w,
            pixel_h,
            reason,
        };
        let _ = self.app.emit(UPDATED_EVENT, event);
    }

    #[cfg(target_os = "macos")]
    fn present_overlays(self: &Arc<Self>, displays: Vec<DisplayInfo>) {
        overlay::present(self.clone(), displays);
    }

    #[cfg(not(target_os = "macos"))]
    fn present_overlays(self: &Arc<Self>, _displays: Vec<DisplayInfo>) {}

    #[cfg(target_os = "macos")]
    pub fn close_overlays(&self) {
        overlay::close_all(&self.app);
    }

    #[cfg(target_os = "macos")]
    pub fn close_overlays_blocking(&self) {
        overlay::close_all_blocking(&self.app);
    }

    #[cfg(not(target_os = "macos"))]
    pub fn close_overlays(&self) {}

    #[cfg(not(target_os = "macos"))]
    pub fn close_overlays_blocking(&self) {}
}

/// 进程内唯一状态：注册到 Tauri 并启动全局快捷键。
pub fn init(app: &AppHandle, port: Arc<dyn ClipboardPort>) -> Arc<SnipState> {
    let state = SnipState::new(app.clone(), port);
    app.manage(Arc::clone(&state));
    if !hotkey::install(app, Arc::clone(&state)) {
        eprintln!("yilan: 截图快捷键 ⌃⇧S 注册失败");
    }
    // 开发/自检逃生口（与 YILAN_PANEL_AUTOSHOW 同性质）：
    // YILAN_SNIP_SELFTEST="x,y,w,h" 在启动后走一遍真实的 会话 → 抓屏 → 落盘 → 复制 链路。
    if let Ok(spec) = std::env::var("YILAN_SNIP_SELFTEST") {
        let state = Arc::clone(&state);
        std::thread::spawn(move || selftest(state, &spec));
    }
    state
}

fn selftest(state: Arc<SnipState>, spec: &str) {
    std::thread::sleep(std::time::Duration::from_millis(900));
    let windows = yilan_platform::snip::list_windows();
    let hits = windows
        .iter()
        .filter(|window| yilan_platform::snip::window_filter::layer_allowed(window.layer))
        .count();
    eprintln!(
        "yilan: 自检窗口列表 {} 条（白名单层级 {hits} 条）",
        windows.len()
    );
    let (session_id, displays) = match state.begin() {
        Ok(pair) => pair,
        Err(error) => {
            eprintln!("yilan: 自检开始会话失败（{}）", error.code());
            return;
        }
    };
    std::thread::sleep(std::time::Duration::from_millis(500));
    let Some(display) = displays.first().copied() else {
        return;
    };
    let numbers: Vec<f64> = spec
        .split(',')
        .filter_map(|part| part.trim().parse::<f64>().ok())
        .collect();
    let rect = if numbers.len() == 4 {
        SnipRect::new(
            display.frame.x + numbers[0],
            display.frame.y + numbers[1],
            numbers[2],
            numbers[3],
        )
    } else {
        SnipRect::new(
            display.frame.x + 200.0,
            display.frame.y + 200.0,
            300.0,
            200.0,
        )
    };
    match state.capture_region(&session_id, display.id, rect) {
        Ok(outcome) => eprintln!(
            "yilan: 自检保存 {:?} 像素 {}x{} 缩放 {} 字节 {}",
            outcome.path, outcome.pixel_w, outcome.pixel_h, outcome.scale, outcome.bytes
        ),
        Err(error) => eprintln!("yilan: 自检抓屏失败（{}）{error}", error.code()),
    }
}
