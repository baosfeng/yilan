//! macOS 贴图窗：NSPanel + NSImageView，无边框 / 置顶 / 非激活拖动 / 跨 Space。
//!
//! 四件套（契约 §1.9）：`.nonactivatingPanel` + `level = screenSaver` +
//! `[canJoinAllSpaces, canJoinAllApplications, fullScreenAuxiliary, stationary]` + 调用方保持 accessory。
//! 显示的是位图（NSImageView），不做自绘——覆盖层自绘在真机不上屏的问题与本模块无关。
//!
//! 纯逻辑（缩放钳制 / 锚点缩放 / 透明度冷却 / 变换 / 恢复池）在 `yilan-core::snip`，这里只做窗口与像素。
//! 重启不恢复（契约 §1.9 / §9 第 4 条）：图像与窗口都在内存，无持久化。

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use objc2::rc::Retained;
use objc2::{define_class, msg_send, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSBackingStoreType, NSEvent, NSEventModifierFlags, NSImageScaling, NSImageView, NSPanel,
    NSScreenSaverWindowLevel, NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_foundation::{NSPoint, NSRect};

use yilan_core::snip::pin::{PinRegistry, PinState};
use yilan_core::snip::pin_image::RgbaBuffer;
use yilan_core::snip::pin_keys::{self, PinCommand};
use yilan_core::snip::{KeyInput, Modifiers, Point, Rect};
use yilan_platform::clipboard::ClipboardPort;

use super::pin_actions::{adjust_alpha_for, reset, transform, zoom_at, zoom_center};
use super::pin_geometry::{
    appkit_to_cg, cg_to_appkit, content_rect, default_origin, next_id, now_ms, ns_image,
    screen_scale, scroll_steps,
};

/// 无边框 + 非激活面板。
const PIN_STYLE: NSWindowStyleMask =
    NSWindowStyleMask::Borderless.union(NSWindowStyleMask::NonactivatingPanel);

pub(crate) struct PinIvars {
    id: u64,
    registry: Arc<Mutex<PinRegistry>>,
}

pub(crate) struct PinEntry {
    pub(crate) id: u64,
    pub(crate) panel: Retained<PinPanel>,
    pub(crate) view: Retained<PinView>,
    /// 原始位图：所有变换都从它算起，连按不会累积失真。
    pub(crate) original: RgbaBuffer,
    /// 当前展示的位图。
    pub(crate) current: RgbaBuffer,
    /// AppKit 全局坐标（左下原点），窗口 frame 的原样副本。
    pub(crate) frame: NSRect,
    pub(crate) scale: f64,
    pub(crate) alpha: f64,
    pub(crate) dragging: bool,
    pub(crate) last_drag_ms: i64,
    pub(crate) source_text: Option<String>,
}

struct DragState {
    id: u64,
    start_x: f64,
    start_y: f64,
    origin_x: f64,
    origin_y: f64,
}

thread_local! {
    pub(crate) static PINS: RefCell<Vec<PinEntry>> = const { RefCell::new(Vec::new()) };
    static DRAG: RefCell<Option<DragState>> = const { RefCell::new(None) };
    static IMAGES: RefCell<HashMap<String, Vec<u8>>> = RefCell::new(HashMap::new());
}

static CLIPBOARD: OnceLock<Arc<dyn ClipboardPort>> = OnceLock::new();

define_class!(
    #[unsafe(super(NSImageView))]
    #[thread_kind = MainThreadOnly]
    #[name = "YilanPinImageView"]
    #[ivars = PinIvars]
    pub(crate) struct PinView;

    impl PinView {
        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            let id = self.ivars().id;
            if event.clickCount() == 2 {
                close(id);
                return;
            }
            let Some(window) = self.window() else {
                return;
            };
            window.makeKeyWindow();
            window.makeFirstResponder(Some(self));
            let start = NSEvent::mouseLocation();
            let origin = window.frame().origin;
            DRAG.with(|slot| {
                *slot.borrow_mut() = Some(DragState {
                    id,
                    start_x: start.x,
                    start_y: start.y,
                    origin_x: origin.x,
                    origin_y: origin.y,
                });
            });
            with_entry(id, |entry| {
                entry.dragging = true;
                entry.last_drag_ms = now_ms();
            });
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, _event: &NSEvent) {
            let Some(drag) = DRAG.with(|slot| {
                slot.borrow().as_ref().map(|drag| DragState {
                    id: drag.id,
                    start_x: drag.start_x,
                    start_y: drag.start_y,
                    origin_x: drag.origin_x,
                    origin_y: drag.origin_y,
                })
            }) else {
                return;
            };
            let now = NSEvent::mouseLocation();
            let x = drag.origin_x + (now.x - drag.start_x);
            let y = drag.origin_y + (now.y - drag.start_y);
            with_entry(drag.id, |entry| {
                entry.panel.setFrameOrigin(NSPoint { x, y });
                entry.frame = entry.panel.frame();
            });
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, _event: &NSEvent) {
            let id = self.ivars().id;
            DRAG.with(|slot| *slot.borrow_mut() = None);
            let now = now_ms();
            with_entry(id, |entry| {
                entry.dragging = false;
                entry.last_drag_ms = now;
                entry.frame = entry.panel.frame();
                sync_geometry(entry);
            });
        }

        #[unsafe(method(scrollWheel:))]
        fn scroll_wheel(&self, event: &NSEvent) {
            let steps = scroll_steps(event);
            if steps == 0.0 {
                return;
            }
            let id = self.ivars().id;
            if event.modifierFlags().contains(NSEventModifierFlags::Control) {
                adjust_alpha_for(id, steps);
            } else {
                let local = event.locationInWindow();
                zoom_at(id, Point::new(local.x, local.y), steps);
            }
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            let id = self.ivars().id;
            let Some(text) = event.characters() else {
                return;
            };
            let flags = event.modifierFlags();
            let mods = Modifiers {
                cmd: flags.contains(NSEventModifierFlags::Command),
                shift: flags.contains(NSEventModifierFlags::Shift),
                alt: flags.contains(NSEventModifierFlags::Option),
                ctrl: flags.contains(NSEventModifierFlags::Control),
            };
            for key in text.to_string().chars() {
                let Some(command) = pin_keys::resolve(KeyInput::char(key, mods)) else {
                    continue;
                };
                apply(id, command);
                return;
            }
        }

        #[unsafe(method(rightMouseDown:))]
        fn right_mouse_down(&self, _event: &NSEvent) {
            // 右键 12 项菜单 M6 不做（契约 §9 未取证项）。
        }
    }
);

define_class!(
    #[unsafe(super(NSPanel))]
    #[thread_kind = MainThreadOnly]
    #[name = "YilanPinPanel"]
    pub(crate) struct PinPanel;

    impl PinPanel {
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key_window(&self) -> bool {
            true
        }

        #[unsafe(method(canBecomeMainWindow))]
        fn can_become_main_window(&self) -> bool {
            false
        }
    }
);

impl PinView {
    fn create(mtm: MainThreadMarker, ivars: PinIvars, frame: NSRect) -> Retained<Self> {
        let allocated = mtm.alloc::<Self>().set_ivars(ivars);
        let view: Retained<Self> = unsafe { msg_send![super(allocated), initWithFrame: frame] };
        view.setImageScaling(NSImageScaling::ScaleAxesIndependently);
        view
    }
}

impl PinPanel {
    fn create(mtm: MainThreadMarker, frame: NSRect, view: &PinView) -> Retained<Self> {
        let allocated = mtm.alloc::<Self>().set_ivars(());
        let panel: Retained<Self> = unsafe {
            msg_send![
                super(allocated),
                initWithContentRect: frame,
                styleMask: PIN_STYLE,
                backing: NSBackingStoreType::Buffered,
                defer: false
            ]
        };
        // 默认 screenSaver（契约 §1.9）；YILAN_PIN_LEVEL=floating 供真机排查用。
        if std::env::var("YILAN_PIN_LEVEL").as_deref() == Ok("floating") {
            panel.setLevel(objc2_app_kit::NSFloatingWindowLevel);
        } else {
            panel.setLevel(NSScreenSaverWindowLevel);
        }
        panel.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::CanJoinAllApplications
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::Stationary,
        );
        panel.setOpaque(false);
        panel.setHasShadow(true);
        panel.setContentView(Some(view));
        panel.setIgnoresMouseEvents(false);
        panel.makeFirstResponder(Some(view));
        panel
    }
}

/// 一张贴图窗的创建请求。
pub struct PinRequest {
    pub bytes: Vec<u8>,
    /// 全局 CG 左上原点（None 时落在鼠标处）。
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub source_text: Option<String>,
}

/// 注入剪贴板（⌘⇧C 复制来源用）。
pub fn install_clipboard(port: Arc<dyn ClipboardPort>) {
    let _ = CLIPBOARD.set(port);
}

/// 创建贴图窗：必须在主线程调用；返回贴图 id。
pub fn create(
    mtm: MainThreadMarker,
    registry: Arc<Mutex<PinRegistry>>,
    request: PinRequest,
) -> Result<u64, String> {
    let decoded = image::load_from_memory(&request.bytes)
        .map_err(|error| format!("解码贴图失败：{error}"))?;
    let rgba = decoded.to_rgba8();
    let buffer = RgbaBuffer::new(rgba.width(), rgba.height(), rgba.into_raw());
    if buffer.is_empty() {
        return Err("贴图尺寸为 0".to_string());
    }
    let id = next_id();
    let point_ratio = 1.0 / screen_scale();
    let width = f64::from(buffer.width) * point_ratio;
    let height = f64::from(buffer.height) * point_ratio;
    let (x, y) = match (request.x, request.y) {
        (Some(x), Some(y)) => (x, y),
        _ => default_origin(width, height),
    };
    let frame = cg_to_appkit(Rect::new(x, y, width, height));
    let image = ns_image(&buffer)?;
    let view = PinView::create(
        mtm,
        PinIvars {
            id,
            registry: Arc::clone(&registry),
        },
        content_rect(frame.size),
    );
    view.setImage(Some(&image));
    let panel = PinPanel::create(mtm, frame, &view);
    panel.setAlphaValue(1.0);
    panel.orderFrontRegardless();
    eprintln!(
        "yilan: 贴图窗 id={id} frame={:?} visible={} occlusion={:?} number={} alpha={}",
        panel.frame(),
        panel.isVisible(),
        panel.occlusionState(),
        panel.windowNumber(),
        panel.alphaValue()
    );
    let image_key = format!("pin-{id}");
    if let Ok(mut pins) = registry.lock() {
        pins.add(PinState {
            frame: Rect::new(x, y, width, height),
            source_text: request.source_text.clone(),
            ..PinState::new(id, image_key.clone(), Rect::new(x, y, width, height))
        });
    }
    IMAGES.with(|cache| {
        cache.borrow_mut().insert(image_key, request.bytes.clone());
    });
    PINS.with(|pins| {
        pins.borrow_mut().push(PinEntry {
            id,
            panel,
            view,
            original: buffer.clone(),
            current: buffer,
            frame,
            scale: 1.0,
            alpha: 1.0,
            dragging: false,
            last_drag_ms: 0,
            source_text: request.source_text,
        });
    });
    Ok(id)
}

/// 关闭：进恢复池（默认 1 张，超出的丢最旧）。
pub fn close(id: u64) {
    let Some(entry) = take_entry(id) else {
        return;
    };
    entry.panel.orderOut(None);
    let registry = entry.view.ivars().registry.clone();
    if let Ok(mut pins) = registry.lock() {
        pins.close(id);
    };
}

/// 销毁：不进恢复池。
pub fn destroy(id: u64) {
    let Some(entry) = take_entry(id) else {
        return;
    };
    entry.panel.orderOut(None);
    let registry = entry.view.ivars().registry.clone();
    if let Ok(mut pins) = registry.lock() {
        pins.destroy(id);
    };
}

/// 全部隐藏 / 显示。
pub fn set_hidden(hidden: bool) {
    PINS.with(|pins| {
        for entry in pins.borrow().iter() {
            if hidden {
                entry.panel.orderOut(None);
            } else {
                entry.panel.orderFrontRegardless();
            }
        }
    });
}

/// 恢复最近关闭的一张（内容尺寸匹配即按原位恢复）。
pub fn restore(
    mtm: MainThreadMarker,
    registry: Arc<Mutex<PinRegistry>>,
) -> Result<Option<u64>, String> {
    let Some(closed) = registry
        .lock()
        .map_err(|_| "贴图状态锁失效".to_string())?
        .restore()
    else {
        return Ok(None);
    };
    let Some(bytes) = IMAGES.with(|cache| cache.borrow().get(&closed.image_key).cloned()) else {
        return Err("贴图图像已失效".to_string());
    };
    let id = create(
        mtm,
        registry,
        PinRequest {
            bytes,
            x: Some(closed.frame.x),
            y: Some(closed.frame.y),
            source_text: None,
        },
    )?;
    Ok(Some(id))
}

/// 调试/自检入口：按一个字符走与键盘相同的命令解析。
pub fn apply_key(id: u64, key: &str) {
    let Some(ch) = key.chars().next() else {
        return;
    };
    if ch == 'r' {
        apply(id, PinCommand::Reset);
        return;
    }
    if let Some(command) = pin_keys::resolve(KeyInput::char(ch, Modifiers::NONE)) {
        apply(id, command);
    }
}

fn take_entry(id: u64) -> Option<PinEntry> {
    PINS.with(|pins| {
        let mut pins = pins.borrow_mut();
        let index = pins.iter().position(|entry| entry.id == id)?;
        Some(pins.remove(index))
    })
}

pub(crate) fn with_entry(id: u64, action: impl FnOnce(&mut PinEntry)) {
    PINS.with(|pins| {
        if let Some(entry) = pins.borrow_mut().iter_mut().find(|entry| entry.id == id) {
            action(entry);
        }
    });
}

fn apply(id: u64, command: PinCommand) {
    match command {
        PinCommand::Close => close(id),
        PinCommand::Destroy => destroy(id),
        PinCommand::Reset => with_entry(id, reset),
        PinCommand::CopySource => copy_source(id),
        PinCommand::Zoom(ratio) => with_entry(id, |entry| zoom_center(entry, ratio)),
        PinCommand::Alpha(steps) => adjust_alpha_for(id, steps),
        PinCommand::Transform(kind) => with_entry(id, |entry| transform(entry, kind)),
    }
}

fn copy_source(id: u64) {
    let text = PINS.with(|pins| {
        pins.borrow()
            .iter()
            .find(|entry| entry.id == id)
            .and_then(|entry| entry.source_text.clone())
    });
    let Some(text) = text else {
        return;
    };
    let Some(port) = CLIPBOARD.get() else {
        return;
    };
    if let Err(error) = port.write_text(&text) {
        eprintln!("yilan: 贴图复制来源失败 {error}");
    }
}

pub(crate) fn sync_geometry(entry: &mut PinEntry) {
    let cg = appkit_to_cg(entry.frame);
    if let Ok(mut pins) = entry.view.ivars().registry.lock() {
        if let Some(pin) = pins.pins_mut().iter_mut().find(|pin| pin.id == entry.id) {
            pin.frame = cg;
            pin.scale = entry.scale;
            pin.alpha = entry.alpha;
        }
    }
}
