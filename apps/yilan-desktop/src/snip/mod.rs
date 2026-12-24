//! 截图会话编排：平台能力（yilan-platform::snip）之上的一次「框选 → 保存/复制」。
//!
//! 覆盖层是 Tauri 透明窗口（见 overlay.rs），绘制与交互在 ui 侧；本模块负责
//! 会话生命周期、抓屏时机（含延时倒计时）、窗口候选与背景图下发。

pub mod base64;
pub mod commands;
pub mod commit_flow;
pub mod export;
pub mod history_commands;
pub mod history_output;
pub mod history_store;
pub mod hotkey;
pub mod multi;
#[cfg(target_os = "macos")]
mod overlay;
#[cfg(target_os = "macos")]
pub mod pin_actions;
pub mod pin_commands;
#[cfg(target_os = "macos")]
pub mod pin_geometry;
pub mod pin_input;
#[cfg(any(target_os = "macos", test))]
pub mod pin_menu;
#[cfg(target_os = "macos")]
mod pin_menu_native;
#[cfg(target_os = "macos")]
pub mod pin_store;
#[cfg(target_os = "macos")]
pub mod pin_window;
pub mod quick_actions;
pub mod scroll;
pub mod sheets;
pub mod upload;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use std::time::{Duration, SystemTime, UNIX_EPOCH};
use yilan_core::snip::geometry::{Point as CorePoint, Rect as CoreRect};
use yilan_core::snip::magnifier;
use yilan_core::snip::{PinRegistry, WindowCandidate};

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

/// 截图会话入口模式（覆盖层 URL `mode=` 与热键动作对应）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SnipMode {
    Region,
    Scroll,
    Ocr,
}

impl SnipMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Region => "region",
            Self::Scroll => "scroll",
            Self::Ocr => "ocr",
        }
    }

    /// 命令 / 环境参数 → 模式；未知值回落 region（不静默变成错误功能）。
    pub fn parse(value: Option<&str>) -> Self {
        match value.map(str::trim) {
            Some("scroll") => Self::Scroll,
            Some("ocr") => Self::Ocr,
            _ => Self::Region,
        }
    }
}

/// 一次进行中的会话：屏幕几何 + 覆盖层创建前取好的窗口列表。
pub struct Session {
    pub id: String,
    pub phase: Phase,
    pub displays: Vec<DisplayInfo>,
    /// 覆盖层创建前取的窗口列表（全局 frame，前后序 = CGWindowList 顶到底）。
    /// 覆盖层按屏裁剪转本地点后下发给前端做悬停 / 点选 / Tab 循环。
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
            pins: Arc::new(Mutex::new(PinRegistry::new(
                crate::settings::SettingsStore::new()
                    .current()
                    .snip
                    .pin_recoverable_count
                    .max(1) as usize,
            ))),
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
        self.begin_with_mode(SnipMode::Region)
    }

    /// 按入口模式开始（热键 scroll / ocr 走这里）：覆盖层 URL 带 `mode=`。
    pub fn begin_with_mode(
        self: &Arc<Self>,
        mode: SnipMode,
    ) -> Result<(String, Vec<DisplayInfo>), CaptureError> {
        self.begin_mode_with_delay(mode, 0)
    }

    /// 带延时的会话：先挂倒计时 HUD（透明、不抢焦点、不拦鼠标），到点收 HUD 再抓屏
    /// 进覆盖层——只有这样才能截到用户刚打开的菜单 / 悬浮层。
    pub fn begin_with_delay(
        self: &Arc<Self>,
        delay_ms: u64,
    ) -> Result<(String, Vec<DisplayInfo>), CaptureError> {
        self.begin_mode_with_delay(SnipMode::Region, delay_ms)
    }

    /// 模式 + 延时；延时倒计时结束后仍以同一模式拉起覆盖层。
    pub fn begin_mode_with_delay(
        self: &Arc<Self>,
        mode: SnipMode,
        delay_ms: u64,
    ) -> Result<(String, Vec<DisplayInfo>), CaptureError> {
        self.ensure_ready()?;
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
        let id = self.next_session_id();
        if delay_ms == 0 {
            self.capture_and_present(id.clone(), displays.clone(), mode)?;
        } else {
            // 倒计时 HUD 不抢焦点：主面板留在屏上会被到点后的抓屏截进去。
            // 托盘与截图页两个延时入口都汇聚到这里，统一先收起面板。
            crate::panel::hide(&self.app);
            self.start_countdown(id.clone(), displays.clone(), delay_ms, mode)?;
        }
        Ok((id, displays))
    }

    fn ensure_ready(&self) -> Result<(), CaptureError> {
        if self.permission_granted() {
            return Ok(());
        }
        // 未授权：给路径，不崩；深链由前端/热键路径决定是否打开。
        self.emit(
            String::new(),
            Phase::Cancelled,
            Some("permission_denied".to_string()),
            None,
            None,
        );
        Err(CaptureError::PermissionDenied)
    }

    /// 倒计时会话：先把 HUD 挂上，抓屏交给倒计时线程（可被取消中断）。
    fn start_countdown(
        self: &Arc<Self>,
        id: String,
        displays: Vec<DisplayInfo>,
        delay_ms: u64,
        mode: SnipMode,
    ) -> Result<(), CaptureError> {
        {
            let Ok(mut slot) = self.inner.lock() else {
                return Err(CaptureError::Failed("会话状态锁失效".to_string()));
            };
            *slot = Some(Session {
                id: id.clone(),
                phase: Phase::Capturing,
                displays: displays.clone(),
                windows: Vec::new(),
                backdrops: Vec::new(),
            });
        }
        self.emit(
            id.clone(),
            Phase::Capturing,
            Some("countdown".to_string()),
            None,
            None,
        );
        if let Err(error) = self.present_countdown(&id, &displays, delay_ms) {
            self.fail_session(&id, &CaptureError::Failed(error.clone()));
            return Err(CaptureError::Failed(error));
        }
        let state = Arc::clone(self);
        std::thread::spawn(move || state.run_countdown(id, displays, delay_ms, mode));
        Ok(())
    }

    /// 倒计时线程：到点先收 HUD（留 100ms 给窗口服务器），再抓屏进覆盖层。
    fn run_countdown(
        self: Arc<Self>,
        id: String,
        displays: Vec<DisplayInfo>,
        delay_ms: u64,
        mode: SnipMode,
    ) {
        std::thread::sleep(Duration::from_millis(delay_ms));
        if !self.session_active(&id) {
            eprintln!("yilan: 延时截图会话已被取消（倒计时结束）");
            return;
        }
        self.close_overlays_blocking();
        std::thread::sleep(Duration::from_millis(100));
        if !self.session_active(&id) {
            eprintln!("yilan: 延时截图会话已被取消（收 HUD 后）");
            return;
        }
        match self.capture_and_present(id, displays, mode) {
            Ok(()) => eprintln!("yilan: 延时截图抓屏完成，覆盖层已上屏"),
            Err(error) => eprintln!("yilan: 延时截图失败（{}）{error}", error.code()),
        }
    }

    fn session_active(&self, id: &str) -> bool {
        self.inner
            .lock()
            .map(|slot| slot.as_ref().is_some_and(|session| session.id == id))
            .unwrap_or(false)
    }

    /// 抓窗口列表 + 背景图（契约 §1.4：都在覆盖层出现之前取），再挂覆盖层。
    fn capture_and_present(
        self: &Arc<Self>,
        id: String,
        displays: Vec<DisplayInfo>,
        mode: SnipMode,
    ) -> Result<(), CaptureError> {
        let windows = list_windows();
        let backdrops = capture_backdrops(&displays);
        if backdrops.is_empty() {
            let error = CaptureError::Failed("整屏背景抓取失败".to_string());
            self.fail_session(&id, &error);
            return Err(error);
        }
        {
            let Ok(mut slot) = self.inner.lock() else {
                return Err(CaptureError::Failed("会话状态锁失效".to_string()));
            };
            *slot = Some(Session {
                id: id.clone(),
                phase: Phase::Capturing,
                displays: displays.clone(),
                windows,
                backdrops,
            });
        }
        self.emit(id.clone(), Phase::Capturing, None, None, None);
        if let Err(error) = self.present_overlays(&id, &displays, mode) {
            self.fail_session(&id, &CaptureError::Failed(error));
            return Err(CaptureError::Failed("覆盖层窗口创建失败".to_string()));
        }
        // 覆盖层上屏后进入 editing（前端挂载与背景图加载都是异步的）。
        if let Ok(mut slot) = self.inner.lock() {
            if let Some(session) = slot.as_mut() {
                if session.id == id {
                    session.phase = Phase::Editing;
                }
            }
        }
        Ok(())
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

    /// 校验会话并取一块屏的几何（多选抓取 / AX 控件探测用；不复制底图）。
    pub fn session_display(
        &self,
        session_id: Option<&str>,
        display_id: u32,
    ) -> Result<(String, DisplayInfo), String> {
        let guard = self
            .inner
            .lock()
            .map_err(|_| "会话状态锁失效".to_string())?;
        let session = guard
            .as_ref()
            .ok_or_else(|| "没有进行中的截图会话".to_string())?;
        if let Some(id) = session_id {
            if session.id != id {
                return Err("截图会话已失效".to_string());
            }
        }
        let display = session
            .displays
            .iter()
            .find(|display| display.id == display_id)
            .copied()
            .ok_or_else(|| format!("屏幕 {display_id} 不可用"))?;
        Ok((session.id.clone(), display))
    }

    /// 本屏窗口候选（本地点、裁到屏内、保持前后序）：覆盖层启动时取一次。
    /// 命中算法在 yilan-core::snip::window_hit，这里只做平台类型映射。
    pub fn overlay_windows(
        &self,
        session_id: &str,
        display_id: u32,
    ) -> Result<Vec<WindowCandidate>, String> {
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
        let display = session
            .displays
            .iter()
            .find(|display| display.id == display_id)
            .copied()
            .ok_or_else(|| format!("屏幕 {display_id} 不可用"))?;
        let display_rect = CoreRect::new(
            display.frame.x,
            display.frame.y,
            display.frame.w,
            display.frame.h,
        );
        let windows: Vec<WindowCandidate> = session
            .windows
            .iter()
            .map(|window| WindowCandidate {
                id: window.id,
                frame: CoreRect::new(
                    window.frame.x,
                    window.frame.y,
                    window.frame.w,
                    window.frame.h,
                ),
                pid: window.pid,
                owner: window.owner.clone(),
                title: window.title.clone(),
                layer: window.layer,
            })
            .collect();
        Ok(yilan_core::snip::window_hit::display_candidates(
            &windows,
            std::process::id() as i32,
            display_rect,
        ))
    }

    /// 从该屏已抓取的底图采样颜色（取色精度对账 / 自检用，走 core 纯函数）。
    pub fn sample_backdrop(
        &self,
        session_id: &str,
        display_id: u32,
        point: CorePoint,
    ) -> Result<(String, String), String> {
        let (display, png) = self
            .commit_target(session_id, display_id)
            .map_err(|error| error.code().to_string())?;
        let bitmap = yilan_platform::snip::compose::Bitmap::from_png(&png)
            .map_err(|error| error.message())?;
        let color = magnifier::sample_at_point(
            bitmap.rgba(),
            bitmap.width() as usize,
            bitmap.height() as usize,
            point,
            display.scale(),
        )
        .ok_or_else(|| "采样点超出底图".to_string())?;
        Ok((magnifier::format_hex(color), magnifier::format_rgb(color)))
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

    /// 取色结果写剪贴板（覆盖层 webview 没有 key 状态，走不了 navigator.clipboard）。
    pub fn copy_text(&self, text: &str) -> Result<(), String> {
        self.port.write_text(text)
    }

    /// 确认成功后的收尾：关覆盖层 → 结束会话 → 广播 done。
    pub fn finish_commit(
        &self,
        session_id: &str,
        display_id: u32,
        global: SnipRect,
        pixel_w: u32,
        pixel_h: u32,
        path: Option<&std::path::Path>,
    ) {
        self.close_overlays();
        self.finish(Phase::Done, Some(session_id.to_string()));
        self.emit(
            session_id.to_string(),
            Phase::Done,
            None,
            Some((display_id, global, pixel_w, pixel_h)),
            path.map(|path| path.to_string_lossy().into_owned()),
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
        let snip = crate::settings::SettingsStore::new().current().snip;
        let path =
            export::save_selection_output(&image.png, scale, &snip, None, export::now_ms(), None)
                .map_err(CaptureError::Failed)?
                .path;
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
        // 新建贴图未显式指定透明度时，用设置 `snip.pinDefaultAlpha`；恢复池重建带原值不受影响。
        let mut request = request;
        if request.alpha.is_none() {
            request.alpha = Some(
                crate::settings::SettingsStore::new()
                    .current()
                    .snip
                    .pin_default_alpha,
            );
        }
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

    /// 跨平台贴图创建入口：内容命令（文本 / 文件 / 颜色）已渲染成 PNG 字节后走这里。
    /// 平台差异收敛在 yilan-platform 的 pin_render；非 macOS 返回清晰错误。
    pub fn pin_create_content(
        &self,
        bytes: Vec<u8>,
        x: Option<f64>,
        y: Option<f64>,
        source_text: Option<String>,
        content: yilan_core::snip::PinContent,
    ) -> Result<u64, String> {
        #[cfg(target_os = "macos")]
        {
            self.pin_create(pin_window::PinRequest {
                bytes,
                x,
                y,
                source_text,
                group: None,
                id: None,
                frame: None,
                scale: None,
                alpha: None,
                rotated: None,
                click_through: None,
                hidden: None,
                content,
            })
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (bytes, x, y, source_text, content);
            Err("贴图窗仅支持 macOS".to_string())
        }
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

    /// 启动恢复：按持久化清单重建贴图窗（M11.6）。
    #[cfg(target_os = "macos")]
    pub fn pin_restore_manifest(
        &self,
        manifest: yilan_core::snip::pin_store::PinManifest,
        records: Vec<(yilan_core::snip::pin_store::PinRecord, Vec<u8>)>,
    ) -> Result<usize, String> {
        let registry = self.pin_registry();
        let app = self.app().clone();
        let (sender, receiver) = std::sync::mpsc::channel();
        app.run_on_main_thread(move || {
            let Some(mtm) = objc2::MainThreadMarker::new() else {
                let _ = sender.send(Err("不在主线程".to_string()));
                return;
            };
            let restored = pin_window::restore_manifest(mtm, registry, &manifest, records);
            let _ = sender.send(Ok(restored));
        })
        .map_err(|error| format!("调度主线程失败：{error}"))?;
        let result: Result<usize, String> = receiver
            .recv_timeout(std::time::Duration::from_secs(8))
            .map_err(|_| "等待主线程超时".to_string())?;
        if let Ok(count) = &result {
            eprintln!("yilan: 贴图重启恢复 {count} 张");
        }
        self.emit_pins();
        result
    }

    /// 把所有鼠标穿透贴图找回普通态（⌃⇧V 热键先走这里）；返回找回张数。
    #[cfg(target_os = "macos")]
    pub fn pin_unlock_click_through(&self) -> Result<usize, String> {
        let app = self.app().clone();
        let (sender, receiver) = std::sync::mpsc::channel();
        app.run_on_main_thread(move || {
            let _ = sender.send(pin_window::release_click_through());
        })
        .map_err(|error| format!("调度主线程失败：{error}"))?;
        let released = receiver
            .recv_timeout(std::time::Duration::from_millis(1500))
            .map_err(|_| "等待主线程超时".to_string())?;
        if released > 0 {
            eprintln!("yilan: 贴图热键找回 {released} 张鼠标穿透贴图为普通态");
            self.emit_pins();
        }
        Ok(released)
    }

    /// 设置单张贴图的鼠标穿透态（命令面用；切换也走这里）。
    #[cfg(target_os = "macos")]
    pub fn pin_set_click_through(&self, id: u64, enabled: bool) -> Result<bool, String> {
        let app = self.app().clone();
        let (sender, receiver) = std::sync::mpsc::channel();
        app.run_on_main_thread(move || {
            let _ = sender.send(pin_window::set_click_through(id, enabled));
        })
        .map_err(|error| format!("调度主线程失败：{error}"))?;
        let changed = receiver
            .recv_timeout(std::time::Duration::from_millis(1500))
            .map_err(|_| "等待主线程超时".to_string())?;
        if changed {
            self.emit_pins();
        }
        Ok(changed)
    }

    /// 分组动作：hide / show / toggle / close。返回是否有动作生效。
    #[cfg(target_os = "macos")]
    pub fn pin_group_action(&self, group: &str, action: &str) -> Result<bool, String> {
        let group = group.trim().to_string();
        let action = action.to_string();
        if group.is_empty() {
            return Ok(false);
        }
        let toggle_to = self
            .pins
            .lock()
            .map(|pins| !pins.group_hidden(&group))
            .unwrap_or(true);
        let app = self.app().clone();
        let (sender, receiver) = std::sync::mpsc::channel();
        app.run_on_main_thread(move || {
            let changed = match action.as_str() {
                "hide" => pin_window::set_group_hidden(&group, true),
                "show" => pin_window::set_group_hidden(&group, false),
                "toggle" => pin_window::set_group_hidden(&group, toggle_to),
                "close" => pin_window::close_group(&group) > 0,
                _ => false,
            };
            let _ = sender.send(changed);
        })
        .map_err(|error| format!("调度主线程失败：{error}"))?;
        let changed = receiver
            .recv_timeout(std::time::Duration::from_millis(1500))
            .map_err(|_| "等待主线程超时".to_string())?;
        if changed {
            self.emit_pins();
        }
        Ok(changed)
    }

    /// 贴图内再标注：取当前位图 PNG + 尺寸 + 像素/点比例。
    #[cfg(target_os = "macos")]
    pub fn pin_edit_backdrop(&self, id: u64) -> Result<(Vec<u8>, u32, u32, f64), String> {
        let app = self.app().clone();
        let (sender, receiver) = std::sync::mpsc::channel();
        app.run_on_main_thread(move || {
            let _ = sender.send(pin_window::edit_backdrop(id));
        })
        .map_err(|error| format!("调度主线程失败：{error}"))?;
        receiver
            .recv_timeout(std::time::Duration::from_millis(1500))
            .map_err(|_| "等待主线程超时".to_string())?
    }

    /// 贴图内再标注：压平 PNG 写回贴图并关闭再标注窗。
    #[cfg(target_os = "macos")]
    pub fn pin_edit_commit(&self, id: u64, png: Vec<u8>) -> Result<(), String> {
        let app = self.app().clone();
        let window_app = app.clone();
        let (sender, receiver) = std::sync::mpsc::channel();
        app.run_on_main_thread(move || {
            let result = pin_window::apply_edit(id, &png);
            if result.is_ok() {
                overlay::close_pin_edit(&window_app, id);
            }
            let _ = sender.send(result);
        })
        .map_err(|error| format!("调度主线程失败：{error}"))?;
        let result: Result<(), String> = receiver
            .recv_timeout(std::time::Duration::from_millis(1500))
            .map_err(|_| "等待主线程超时".to_string())?;
        if result.is_ok() {
            self.emit_pins();
        }
        result
    }

    /// 贴图内再标注取消：恢复贴图显示并关闭再标注窗。
    #[cfg(target_os = "macos")]
    pub fn pin_edit_cancel(&self, id: u64) -> Result<(), String> {
        let app = self.app().clone();
        let window_app = app.clone();
        app.run_on_main_thread(move || {
            pin_window::end_edit(id);
            overlay::close_pin_edit(&window_app, id);
        })
        .map_err(|error| format!("调度主线程失败：{error}"))?;
        self.emit_pins();
        Ok(())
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
    fn present_overlays(
        &self,
        session_id: &str,
        displays: &[DisplayInfo],
        mode: SnipMode,
    ) -> Result<(), String> {
        overlay::present(&self.app, session_id, displays, mode.as_str()).map(|_| ())
    }

    #[cfg(not(target_os = "macos"))]
    fn present_overlays(
        &self,
        _session_id: &str,
        _displays: &[DisplayInfo],
        _mode: SnipMode,
    ) -> Result<(), String> {
        Err("当前平台没有覆盖层".to_string())
    }

    #[cfg(target_os = "macos")]
    fn present_countdown(
        &self,
        session_id: &str,
        displays: &[DisplayInfo],
        delay_ms: u64,
    ) -> Result<(), String> {
        overlay::present_countdown(&self.app, session_id, displays, delay_ms)
    }

    #[cfg(not(target_os = "macos"))]
    fn present_countdown(
        &self,
        _session_id: &str,
        _displays: &[DisplayInfo],
        _delay_ms: u64,
    ) -> Result<(), String> {
        Err("当前平台没有覆盖层".to_string())
    }

    #[cfg(target_os = "macos")]
    pub fn close_overlays(&self) {
        overlay::close_all(&self.app);
    }

    #[cfg(target_os = "macos")]
    pub fn close_overlays_blocking(&self) {
        // 等窗口真的从窗口服务器消失再抓屏；否则倒计时 HUD / 覆盖层会被截进去。
        overlay::close_all_blocking(&self.app);
    }

    #[cfg(not(target_os = "macos"))]
    pub fn close_overlays(&self) {}

    #[cfg(not(target_os = "macos"))]
    pub fn close_overlays_blocking(&self) {}
}

/// 进程内唯一状态：注册到 Tauri 并启动全局快捷键。
pub fn init(
    app: &AppHandle,
    port: Arc<dyn ClipboardPort>,
    settings: Arc<crate::settings::SettingsStore>,
) -> Arc<SnipState> {
    let state = SnipState::new(app.clone(), Arc::clone(&port));
    app.manage(Arc::clone(&state));
    // 六个全局热键按设置注册；注册失败的键在设置页回显「被占用」，不静默。
    hotkey::install(app, Arc::clone(&state), settings);
    // 开发/自检逃生口：YILAN_SNIP_AUTOSTART=<ms> 启动后自动开一次截图会话（免按热键）。
    // 叠加 YILAN_SNIP_AUTOSTART_DELAY=<ms> 则走延时截图（验证倒计时 HUD）。
    if let Ok(delay) = std::env::var("YILAN_SNIP_AUTOSTART") {
        let state = Arc::clone(&state);
        std::thread::spawn(move || {
            let delay = delay.parse::<u64>().unwrap_or(1200);
            std::thread::sleep(Duration::from_millis(delay));
            let countdown = std::env::var("YILAN_SNIP_AUTOSTART_DELAY")
                .ok()
                .and_then(|value| value.parse::<u64>().ok())
                .unwrap_or(0);
            if countdown == 0 {
                hotkey::start(&state);
                return;
            }
            if !state.permission_granted() {
                eprintln!("yilan: 延时截图自检需要屏幕录制权限");
                return;
            }
            if let Err(error) = state.begin_with_delay(countdown) {
                eprintln!("yilan: 延时截图自检失败（{}）", error.code());
            }
        });
    }
    // 取色精度对账：YILAN_SNIP_SAMPLE_SELFTEST="x,y;x,y"（本屏本地点）在会话就绪后
    // 从已抓底图逐点采样并打印 hex，用于和独立 screencapture + PIL 的像素值对照。
    if let Ok(spec) = std::env::var("YILAN_SNIP_SAMPLE_SELFTEST") {
        let state = Arc::clone(&state);
        std::thread::spawn(move || sample_selftest(state, &spec));
    }
    #[cfg(target_os = "macos")]
    {
        pin_window::install_clipboard(port.clone());
        // 贴图内再标注窗（Tauri 覆盖层风格）与启动恢复都需要 AppHandle。
        pin_window::install_app(app.clone());
    }
    // M11.6 重启恢复：读 <config_dir>/yilan/pins.json + pins/*.png，按清单重建贴图窗。
    // 不阻塞启动；留 900ms 给 NSApplication / 主线程就绪。
    #[cfg(target_os = "macos")]
    if let Some(store) = pin_store::install() {
        let state = Arc::clone(&state);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(900));
            let (manifest, records) = store.load_restorable();
            if records.is_empty() {
                return;
            }
            match state.pin_restore_manifest(manifest, records) {
                Ok(count) => eprintln!("yilan: 启动恢复贴图 {count} 张"),
                Err(error) => eprintln!("yilan: 启动恢复贴图失败：{error}"),
            }
        });
    }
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
    // 开发/自检逃生口：YILAN_SCROLL_SELFTEST="[delayMs,]x,y,w,h" 直接跑一次滚动截图，
    // 真机验收拼接质量用（覆盖层点击链路之外的同一条抓取 / 拼接 / 落盘路径）。
    if let Ok(spec) = std::env::var("YILAN_SCROLL_SELFTEST") {
        let port = Arc::clone(&port);
        std::thread::spawn(move || scroll::selftest(&spec, port.as_ref()));
    }
    state
}

/// 贴图自检：按逗号分隔的图片路径各贴一张，常驻等真机截图。
/// `YILAN_PIN_SELFTEST_GROUP` 给自建贴图分组；`YILAN_PIN_SELFTEST_ACTIONS` 逗号分隔：
/// clickThrough / hideGroup / showGroup / destroyFirst / unlock（后两者含延时，给重启恢复用）。
#[cfg(target_os = "macos")]
fn pin_selftest(state: Arc<SnipState>, spec: &str) {
    std::thread::sleep(std::time::Duration::from_millis(700));
    let group = std::env::var("YILAN_PIN_SELFTEST_GROUP")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let actions = std::env::var("YILAN_PIN_SELFTEST_ACTIONS").unwrap_or_default();
    let wants = |name: &str| actions.split(',').any(|item| item.trim() == name);
    let paths: Vec<&str> = spec
        .split(',')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();
    let mut created: Vec<u64> = Vec::new();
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
            group: group.clone(),
            id: None,
            frame: None,
            scale: None,
            alpha: None,
            rotated: None,
            click_through: None,
            hidden: None,
            content: yilan_core::snip::PinContent::Image,
        }) {
            Ok(id) => {
                eprintln!("yilan: 贴图自检创建 id={id} 图 {path}");
                created.push(id);
            }
            Err(error) => eprintln!("yilan: 贴图自检失败 {error}"),
        }
    }
    if wants("clickThrough") {
        for id in &created {
            match state.pin_set_click_through(*id, true) {
                Ok(changed) => eprintln!("yilan: 贴图自检 clickThrough id={id} → {changed}"),
                Err(error) => eprintln!("yilan: 贴图自检 clickThrough id={id} 失败 {error}"),
            }
        }
        let ids = state
            .pin_registry()
            .lock()
            .map(|pins| pins.click_through_ids())
            .unwrap_or_default();
        eprintln!("yilan: 贴图自检 穿透状态 {} 张 = {ids:?}", ids.len());
    }
    if wants("hideGroup") {
        if let Some(group) = group.as_deref() {
            match state.pin_group_action(group, "hide") {
                Ok(changed) => eprintln!("yilan: 贴图自检 hideGroup {group} → {changed}"),
                Err(error) => eprintln!("yilan: 贴图自检 hideGroup 失败 {error}"),
            }
        }
    }
    if wants("showGroup") {
        if let Some(group) = group.as_deref() {
            match state.pin_group_action(group, "show") {
                Ok(changed) => eprintln!("yilan: 贴图自检 showGroup {group} → {changed}"),
                Err(error) => eprintln!("yilan: 贴图自检 showGroup 失败 {error}"),
            }
        }
    }
    if wants("destroyFirst") {
        // 等重启恢复线程（900ms + 主线程重建）完成后再销毁第一张，验证删除清理。
        std::thread::sleep(std::time::Duration::from_millis(1500));
        let first = state
            .pin_registry()
            .lock()
            .ok()
            .and_then(|pins| pins.pins().first().map(|pin| pin.id));
        if let Some(id) = first {
            match state.pin_close(id, true) {
                Ok(()) => eprintln!("yilan: 贴图自检 destroyFirst id={id} 已销毁"),
                Err(error) => eprintln!("yilan: 贴图自检 destroyFirst 失败 {error}"),
            }
        }
    }
    if wants("unlock") {
        std::thread::sleep(std::time::Duration::from_millis(2200));
        match state.pin_unlock_click_through() {
            Ok(count) => eprintln!("yilan: 贴图自检 unlock 找回 {count} 张穿透贴图"),
            Err(error) => eprintln!("yilan: 贴图自检 unlock 失败 {error}"),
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

/// 取色自检：会话就绪后从已抓底图逐点采样，打印 hex / rgb（不经过前端）。
fn sample_selftest(state: Arc<SnipState>, spec: &str) {
    // 等会话就绪（延时会话会先跑倒计时），最多 15s。
    let deadline = std::time::Instant::now() + Duration::from_secs(15);
    let target = loop {
        let ready = {
            let Ok(slot) = state.inner.lock() else {
                return;
            };
            slot.as_ref()
                .filter(|session| !session.backdrops.is_empty())
                .and_then(|session| {
                    session
                        .displays
                        .first()
                        .map(|display| (session.id.clone(), display.id))
                })
        };
        if let Some(target) = ready {
            break target;
        }
        if std::time::Instant::now() >= deadline {
            eprintln!("yilan: 取色自检没有进行中的会话");
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let (session_id, display_id) = target;
    for (index, part) in spec.split(';').enumerate() {
        let numbers: Vec<f64> = part
            .split(',')
            .filter_map(|value| value.trim().parse::<f64>().ok())
            .collect();
        if numbers.len() != 2 {
            continue;
        }
        let point = CorePoint::new(numbers[0], numbers[1]);
        match state.sample_backdrop(&session_id, display_id, point) {
            Ok((hex, rgb)) => eprintln!(
                "yilan: 取色自检 点{} ({}, {}) = {hex} / {rgb}",
                index + 1,
                numbers[0],
                numbers[1]
            ),
            Err(error) => eprintln!("yilan: 取色自检 点{} 失败：{error}", index + 1),
        }
    }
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
