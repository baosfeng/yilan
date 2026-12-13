//! 截图会话编排：平台能力（yilan-platform::snip）之上的一次「框选 → 保存/复制」。
//!
//! 覆盖层是原生 NSPanel（见 `overlay.rs`），不走 Tauri 窗口；标注合成下一轮做。

pub mod base64;
pub mod commands;
pub mod export;
pub mod hotkey;
#[cfg(target_os = "macos")]
mod overlay;
#[cfg(target_os = "macos")]
pub mod pin_actions;
pub mod pin_commands;
#[cfg(target_os = "macos")]
pub mod pin_geometry;
#[cfg(target_os = "macos")]
pub mod pin_window;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use std::time::{SystemTime, UNIX_EPOCH};
use yilan_core::snip::PinRegistry;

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
    /// 覆盖层背景图：每屏一张整屏 PNG（会话开始时抓，确认时直接裁它，不再抓一次）。
    pub backdrops: Vec<DisplayBackdrop>,
}

/// 一块屏的整屏截图（覆盖层背景）。
pub struct DisplayBackdrop {
    pub display_id: u32,
    pub png: Vec<u8>,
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
    /// 贴图窗纯状态（面板本身在主线程）。重启不恢复，见 M6 契约 §1.9。
    pins: Arc<Mutex<PinRegistry>>,
}

impl SnipState {
    pub fn new(app: AppHandle, port: Arc<dyn ClipboardPort>) -> Arc<Self> {
        Arc::new(Self {
            app,
            port,
            inner: Mutex::new(None),
            serial: AtomicU64::new(0),
            pins: Arc::new(Mutex::new(PinRegistry::new(1))),
        })
    }

    pub fn app(&self) -> &AppHandle {
        &self.app
    }

    pub fn permission_granted(&self) -> bool {
        permission::screen_recording_granted()
    }

    pub fn pin_registry(&self) -> Arc<Mutex<PinRegistry>> {
        Arc::clone(&self.pins)
    }

    /// 当前会话 id（无会话为 None）。
    #[allow(dead_code)] // 面板/调试用，IPC 走 session id 而非轮询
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
        // 背景图同样要在覆盖层出现之前抓，否则会把覆盖层自己截进去（单屏约 0.2s）。
        let backdrops = capture_backdrops(&displays);
        if backdrops.is_empty() {
            self.emit(
                String::new(),
                Phase::Cancelled,
                Some("backdrop_failed".to_string()),
                None,
                None,
            );
            return Err(CaptureError::Failed("整屏背景抓取失败".to_string()));
        }
        let id = self.next_session_id();
        let session = Session {
            id: id.clone(),
            phase: Phase::Capturing,
            displays: displays.clone(),
            windows,
            backdrops,
        };
        if let Ok(mut slot) = self.inner.lock() {
            *slot = Some(session);
        }
        self.emit(id.clone(), Phase::Capturing, None, None, None);
        if let Err(error) = self.present_overlays(&id, &displays) {
            self.fail_session(&id, &CaptureError::Failed(error));
            return Err(CaptureError::Failed("覆盖层窗口创建失败".to_string()));
        }
        // 覆盖层上屏后进入 editing（前端挂载与背景图加载都是异步的）。
        if let Ok(mut slot) = self.inner.lock() {
            if let Some(session) = slot.as_mut() {
                session.phase = Phase::Editing;
            }
        }
        Ok((id, displays))
    }

    /// 覆盖层背景图（整屏截图 PNG）；IPC 直接给 data URL。
    pub fn backdrop_png(&self, session_id: &str, display_id: u32) -> Result<Vec<u8>, String> {
        let guard = self
            .inner
            .lock()
            .map_err(|_| "会话状态锁失效".to_string())?;
        let session = guard
            .as_ref()
            .ok_or_else(|| "没有进行中的截图会话".to_string())?;
        if session.id != session_id {
            return Err("截图会话已失效".to_string());
        }
        session
            .backdrops
            .iter()
            .find(|backdrop| backdrop.display_id == display_id)
            .map(|backdrop| backdrop.png.clone())
            .ok_or_else(|| format!("屏幕 {display_id} 没有背景图"))
    }

    /// 确认所需的两件东西：屏几何 + 背景 PNG。
    pub fn commit_target(
        &self,
        session_id: &str,
        display_id: u32,
    ) -> Result<(DisplayInfo, Vec<u8>), CaptureError> {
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
            .copied()
            .ok_or(CaptureError::DisplayUnavailable(display_id))?;
        let backdrop = session
            .backdrops
            .iter()
            .find(|backdrop| backdrop.display_id == display_id)
            .map(|backdrop| backdrop.png.clone())
            .ok_or_else(|| CaptureError::Failed("该屏没有背景图".to_string()))?;
        Ok((display, backdrop))
    }

    /// 复制 PNG 到剪贴板（失败只记日志，不打断落盘）。
    #[allow(dead_code)] // 覆盖层路的复制出口，接线中
    pub fn copy_image(&self, png: &[u8]) {
        if let Err(error) = self.port.write_image(png, export::PNG_UTI) {
            eprintln!("yilan: 截图复制到剪贴板失败 {error}");
        }
    }

    /// 确认成功后的收尾：关覆盖层 → 结束会话 → 广播 done。
    pub fn finish_commit(
        &self,
        session_id: &str,
        display_id: u32,
        global: SnipRect,
        pixel_w: u32,
        pixel_h: u32,
        path: &std::path::Path,
    ) {
        self.close_overlays();
        self.finish(Phase::Done, Some(session_id.to_string()));
        self.emit(
            session_id.to_string(),
            Phase::Done,
            None,
            Some((display_id, global, pixel_w, pixel_h)),
            Some(path.to_string_lossy().into_owned()),
        );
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

    /// 贴图事件：只广播数量与隐藏态（前端不参与决策）。
    #[cfg(target_os = "macos")]
    fn emit_pins(&self) {
        let (count, hidden) = self
            .pins
            .lock()
            .map(|pins| (pins.len(), pins.is_hidden()))
            .unwrap_or((0, false));
        let _ = self.app.emit(
            "yilan://snip-pins",
            serde_json::json!({ "count": count, "hidden": hidden }),
        );
    }

    /// 新建贴图窗：调度到主线程（NSPanel 只能主线程创建）。
    #[cfg(target_os = "macos")]
    pub fn pin_create(&self, request: pin_window::PinRequest) -> Result<u64, String> {
        let registry = self.pin_registry();
        let app = self.app().clone();
        let (sender, receiver) = std::sync::mpsc::channel();
        app.run_on_main_thread(move || {
            let Some(mtm) = objc2::MainThreadMarker::new() else {
                return;
            };
            let _ = sender.send(pin_window::create(mtm, registry, request));
        })
        .map_err(|error| format!("调度主线程失败：{error}"))?;
        // 大图解码 + 重编码在主线程完成，给足 5s。
        let result = receiver
            .recv_timeout(std::time::Duration::from_millis(5000))
            .map_err(|_| "等待主线程超时".to_string())?;
        if result.is_ok() {
            self.emit_pins();
        }
        result
    }

    /// 关闭（进恢复池）/ 销毁 / 重置 / 隐藏全部。
    #[cfg(target_os = "macos")]
    pub fn pin_close(&self, id: u64, destroy: bool) -> Result<(), String> {
        let app = self.app().clone();
        app.run_on_main_thread(move || {
            if destroy {
                pin_window::destroy(id);
            } else {
                pin_window::close(id);
            }
        })
        .map_err(|error| format!("调度主线程失败：{error}"))?;
        self.emit_pins();
        Ok(())
    }

    #[cfg(target_os = "macos")]
    pub fn pin_hide_all(&self, hidden: bool) -> Result<(), String> {
        if let Ok(mut pins) = self.pins.lock() {
            pins.set_hidden(hidden);
        }
        let app = self.app().clone();
        app.run_on_main_thread(move || pin_window::set_hidden(hidden))
            .map_err(|error| format!("调度主线程失败：{error}"))?;
        self.emit_pins();
        Ok(())
    }

    /// 调试/自检入口：按一个字符触发贴图窗命令（`1`–`6` 变换、`+`/`-` 缩放、`r` 重置）。
    #[cfg(target_os = "macos")]
    pub fn pin_key(&self, id: u64, key: impl Into<String>) -> Result<(), String> {
        let key = key.into();
        let app = self.app().clone();
        app.run_on_main_thread(move || {
            pin_window::apply_key(id, &key);
        })
        .map_err(|error| format!("调度主线程失败：{error}"))?;
        self.emit_pins();
        Ok(())
    }

    #[cfg(target_os = "macos")]
    pub fn pin_restore(&self) -> Result<Option<u64>, String> {
        let registry = self.pin_registry();
        let app = self.app().clone();
        let (sender, receiver) = std::sync::mpsc::channel();
        app.run_on_main_thread(move || {
            let Some(mtm) = objc2::MainThreadMarker::new() else {
                return;
            };
            let _ = sender.send(pin_window::restore(mtm, registry));
        })
        .map_err(|error| format!("调度主线程失败：{error}"))?;
        let result = receiver
            .recv_timeout(std::time::Duration::from_millis(1500))
            .map_err(|_| "等待主线程超时".to_string())?;
        self.emit_pins();
        result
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
    fn present_overlays(&self, session_id: &str, displays: &[DisplayInfo]) -> Result<(), String> {
        overlay::present(&self.app, session_id, displays).map(|_| ())
    }

    #[cfg(not(target_os = "macos"))]
    fn present_overlays(&self, _session_id: &str, _displays: &[DisplayInfo]) -> Result<(), String> {
        Err("当前平台没有覆盖层".to_string())
    }

    #[cfg(target_os = "macos")]
    pub fn close_overlays(&self) {
        overlay::close_all(&self.app);
    }

    #[cfg(target_os = "macos")]
    pub fn close_overlays_blocking(&self) {
        // 覆盖层是 Tauri 窗口：close 同步发起，留一帧给窗口服务器收尾即可，
        // 抓屏前另有 60ms 等待（见 capture_region）。
        overlay::close_all(&self.app);
    }

    #[cfg(not(target_os = "macos"))]
    pub fn close_overlays(&self) {}

    #[cfg(not(target_os = "macos"))]
    pub fn close_overlays_blocking(&self) {}
}

/// 进程内唯一状态：注册到 Tauri 并启动全局快捷键。
pub fn init(app: &AppHandle, port: Arc<dyn ClipboardPort>) -> Arc<SnipState> {
    let state = SnipState::new(app.clone(), Arc::clone(&port));
    app.manage(Arc::clone(&state));
    if !hotkey::install(app, Arc::clone(&state)) {
        eprintln!("yilan: 截图快捷键 ⌃⇧S 注册失败");
    }
    // 开发/自检逃生口：YILAN_SNIP_AUTOSTART=<ms> 启动后自动开一次截图会话（免按热键）。
    if let Ok(delay) = std::env::var("YILAN_SNIP_AUTOSTART") {
        let state = Arc::clone(&state);
        std::thread::spawn(move || {
            let delay = delay.parse::<u64>().unwrap_or(1200);
            std::thread::sleep(std::time::Duration::from_millis(delay));
            hotkey::start(&state);
        });
    }
    #[cfg(target_os = "macos")]
    pin_window::install_clipboard(port);
    // 开发/自检逃生口：YILAN_PIN_SELFTEST="a.png,b.png" 贴两张图并常驻，供真机截图验收。
    #[cfg(target_os = "macos")]
    if let Ok(spec) = std::env::var("YILAN_PIN_SELFTEST") {
        let state = Arc::clone(&state);
        std::thread::spawn(move || pin_selftest(state, &spec));
    }
    // 开发/自检逃生口（与 YILAN_PANEL_AUTOSHOW 同性质）：
    // YILAN_SNIP_SELFTEST="x,y,w,h" 在启动后走一遍真实的 会话 → 抓屏 → 落盘 → 复制 链路。
    if let Ok(spec) = std::env::var("YILAN_SNIP_SELFTEST") {
        let state = Arc::clone(&state);
        std::thread::spawn(move || selftest(state, &spec));
    }
    state
}

/// 贴图自检：按逗号分隔的图片路径各贴一张，常驻等真机截图。
#[cfg(target_os = "macos")]
fn pin_selftest(state: Arc<SnipState>, spec: &str) {
    std::thread::sleep(std::time::Duration::from_millis(700));
    let paths: Vec<&str> = spec
        .split(',')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();
    for (index, path) in paths.iter().enumerate() {
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) => {
                eprintln!("yilan: 贴图自检读图失败 {path}：{error}");
                continue;
            }
        };
        let offset = 80.0 + index as f64 * 60.0;
        let x = Some(offset);
        let y = Some(offset);
        match state.pin_create(pin_window::PinRequest {
            bytes,
            x,
            y,
            source_text: Some(format!("贴图自检 {path}")),
        }) {
            Ok(id) => eprintln!("yilan: 贴图自检创建 id={id} 图 {path}"),
            Err(error) => eprintln!("yilan: 贴图自检失败 {error}"),
        }
    }
}

/// 每块屏抓一张整屏 PNG 作为覆盖层背景（并行，单屏约 0.2s）。
fn capture_backdrops(displays: &[DisplayInfo]) -> Vec<DisplayBackdrop> {
    let handles: Vec<_> = displays
        .iter()
        .map(|display| {
            let display = *display;
            std::thread::spawn(move || match capture_region(display.id, &display.frame) {
                Ok(image) => Some(DisplayBackdrop {
                    display_id: display.id,
                    png: image.png,
                }),
                Err(error) => {
                    eprintln!("yilan: 整屏背景抓取失败（屏 {}）：{error}", display.id);
                    None
                }
            })
        })
        .collect();
    handles
        .into_iter()
        .filter_map(|handle| handle.join().ok().flatten())
        .collect()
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
