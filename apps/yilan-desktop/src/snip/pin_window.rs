//! macOS 贴图窗：NSPanel + NSImageView，无边框 / 置顶 / 非激活拖动 / 跨 Space。
//!
//! 四件套（契约 §1.9）：`.nonactivatingPanel` + `level = screenSaver` +
//! `[canJoinAllSpaces, canJoinAllApplications, fullScreenAuxiliary, stationary]` + 调用方保持 accessory。
//! 显示的是位图（NSImageView），不做自绘——覆盖层自绘在真机不上屏的问题与本模块无关。
//!
//! 纯逻辑（缩放钳制 / 锚点缩放 / 透明度冷却 / 变换 / 恢复池）在 `yilan-core::snip`，这里只做窗口与像素。
//! M11.6 起：贴图清单 + 图片落盘到 `<config_dir>/yilan/`（启动恢复 / 删除清理），
//! 右键切换鼠标穿透（⌃⇧V 热键找回普通态）、分组显隐 / 关闭、空格进覆盖层风格再标注窗。

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use objc2::rc::Retained;
use objc2::{define_class, msg_send, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSBackingStoreType, NSEvent, NSEventModifierFlags, NSImageScaling, NSImageView, NSPanel,
    NSScreenSaverWindowLevel, NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_foundation::{NSPoint, NSRect, NSSize};

use tauri::AppHandle;

use yilan_core::snip::pin::{clamp_alpha, clamp_pin_scale, PinRegistry, PinState};
use yilan_core::snip::pin_content::PinContent;
use yilan_core::snip::pin_image::{RgbaBuffer, PIN_KEY_ZOOM_STEP};
use yilan_core::snip::pin_keys::{self, PinCommand};
use yilan_core::snip::pin_store::{PinManifest, PinRecord, PIN_MANIFEST_VERSION};
use yilan_core::snip::{KeyInput, Modifiers, Point, Rect};
use yilan_platform::clipboard::ClipboardPort;

use super::pin_actions::{adjust_alpha_for, reset, transform, zoom_at, zoom_center};
use super::pin_geometry::{
    appkit_to_cg, cg_to_appkit, content_rect, default_origin, next_id, now_ms, ns_image,
    reserve_ids, screen_scale, scroll_steps,
};
use super::pin_store;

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
    /// 90° 旋转累计次数（0–3）；画面本身已是最终位图（current）。
    pub(crate) rotated: u8,
    pub(crate) group: Option<String>,
    pub(crate) click_through: bool,
    /// 正在覆盖层风格的再标注窗里编辑：编辑期间隐藏本贴图，结束后按显隐态恢复。
    pub(crate) editing: bool,
    /// 内容来源类型（图片 / 文本 / 文件 / 颜色）；随清单持久化。
    pub(crate) content: PinContent,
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
    static PERSIST_SUPPRESSED: Cell<usize> = const { Cell::new(0) };
    static REGISTRY: RefCell<Option<Arc<Mutex<PinRegistry>>>> = const { RefCell::new(None) };
}

static CLIPBOARD: OnceLock<Arc<dyn ClipboardPort>> = OnceLock::new();
static APP: OnceLock<AppHandle> = OnceLock::new();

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
        fn right_mouse_down(&self, event: &NSEvent) {
            // M21：右键弹出原生菜单（原型 14-pin-menu）；菜单内「点击穿透 / 找回穿透」切换后
            // 窗口不再接鼠标事件，由 ⌃⇧V 热键找回普通态（既有口径保留）。
            let id = self.ivars().id;
            super::pin_menu_native::show_context_menu(id, self, event);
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
    pub group: Option<String>,
    /// 重启恢复时复用原 id；None = 新分配。
    pub id: Option<u64>,
    /// 恢复时的完整 frame（缩放 / 旋转后的尺寸与位置）；None = 按图像尺寸算。
    pub frame: Option<Rect>,
    pub scale: Option<f64>,
    pub alpha: Option<f64>,
    pub rotated: Option<u8>,
    pub click_through: Option<bool>,
    /// 恢复时该贴图所属分组处于隐藏态（建窗但不 orderFront）。
    pub hidden: Option<bool>,
    /// 内容来源类型；旧调用方 / 旧清单缺省为 Image。
    pub content: PinContent,
}

/// 注入剪贴板（⌘⇧C 复制来源用）。
pub fn install_clipboard(port: Arc<dyn ClipboardPort>) {
    let _ = CLIPBOARD.set(port);
}

/// 注入 Tauri AppHandle（再标注窗需要建 Tauri 覆盖层窗口）。
pub fn install_app(app: AppHandle) {
    let _ = APP.set(app);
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
    let id = match request.id {
        Some(id) => {
            reserve_ids(id);
            id
        }
        None => next_id(),
    };
    let point_ratio = 1.0 / screen_scale();
    let width = f64::from(buffer.width) * point_ratio;
    let height = f64::from(buffer.height) * point_ratio;
    let (x, y) = match (request.x, request.y) {
        (Some(x), Some(y)) => (x, y),
        _ => default_origin(width, height),
    };
    let frame_cg = request.frame.unwrap_or(Rect::new(x, y, width, height));
    let frame = cg_to_appkit(frame_cg);
    let scale = clamp_pin_scale(request.scale.unwrap_or(1.0));
    let alpha = clamp_alpha(request.alpha.unwrap_or(1.0));
    let rotated = request.rotated.unwrap_or(0) % 4;
    let group = request
        .group
        .map(|group| group.trim().to_string())
        .filter(|group| !group.is_empty());
    let click_through = request.click_through.unwrap_or(false);
    let hidden = request.hidden.unwrap_or(false);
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
    panel.setAlphaValue(alpha);
    panel.setIgnoresMouseEvents(click_through);
    if !hidden {
        panel.orderFrontRegardless();
        // M23 B11：创建即成为 key window + 第一响应者（无需先点一下才能接收键盘）。
        panel.makeKeyWindow();
        panel.makeFirstResponder(Some(&view));
    }
    eprintln!(
        "yilan: 贴图窗 id={id} frame={:?} visible={} occlusion={:?} number={} alpha={alpha} scale={scale} rotated={rotated} group={group:?} clickThrough={click_through} hidden={hidden}",
        panel.frame(),
        panel.isVisible(),
        panel.occlusionState(),
        panel.windowNumber(),
    );
    let image_key = format!("pin-{id}");
    if let Ok(mut pins) = registry.lock() {
        pins.add(PinState {
            frame: frame_cg,
            scale,
            alpha,
            rotated,
            group: group.clone(),
            click_through,
            source_text: request.source_text.clone(),
            content: request.content.clone(),
            ..PinState::new(id, image_key.clone(), frame_cg)
        });
    }
    IMAGES.with(|cache| {
        cache.borrow_mut().insert(image_key, request.bytes.clone());
    });
    REGISTRY.with(|slot| *slot.borrow_mut() = Some(Arc::clone(&registry)));
    let entry = PinEntry {
        id,
        panel,
        view,
        original: buffer.clone(),
        current: buffer,
        frame,
        scale,
        alpha,
        dragging: false,
        last_drag_ms: 0,
        source_text: request.source_text,
        rotated,
        group,
        click_through,
        editing: false,
        content: request.content,
    };
    save_entry_image(&entry);
    PINS.with(|pins| pins.borrow_mut().push(entry));
    persist();
    Ok(id)
}

/// 关闭：进恢复池（默认 1 张，超出的丢最旧）；关闭的贴图不再持久化（清单移除 + 删图）。
pub fn close(id: u64) {
    let Some(entry) = take_entry(id) else {
        return;
    };
    entry.panel.orderOut(None);
    let registry = entry.view.ivars().registry.clone();
    if let Ok(mut pins) = registry.lock() {
        // 关窗进恢复池前同步设置 `snip.pinRecoverableCount`（1–10，core 再钳制）。
        let limit = crate::settings::SettingsStore::new()
            .current()
            .snip
            .pin_recoverable_count;
        pins.set_recover_limit(limit.max(1) as usize);
        pins.close(id);
    };
    remove_persisted_image(id);
    persist();
}

/// 销毁：不进恢复池；同样从持久化清单移除并删图。
pub fn destroy(id: u64) {
    let Some(entry) = take_entry(id) else {
        return;
    };
    entry.panel.orderOut(None);
    let registry = entry.view.ivars().registry.clone();
    if let Ok(mut pins) = registry.lock() {
        pins.destroy(id);
    };
    remove_persisted_image(id);
    persist();
}

/// 全部隐藏 / 显示（分组隐藏态仍生效：显示全部不会越过 group hidden）。
pub fn set_hidden(hidden: bool) {
    PINS.with(|pins| {
        for entry in pins.borrow().iter() {
            if hidden {
                entry.panel.orderOut(None);
            } else if !entry_hidden_by_group(entry) {
                entry.panel.orderFrontRegardless();
            }
        }
    });
}

fn entry_hidden_by_group(entry: &PinEntry) -> bool {
    let Some(group) = entry.group.as_deref() else {
        return false;
    };
    entry
        .view
        .ivars()
        .registry
        .lock()
        .map(|pins| pins.group_hidden(group))
        .unwrap_or(false)
}

/// 恢复最近关闭的一张：带原 frame / 缩放 / 透明度 / 旋转 / 分组，按原位重建面板。
pub fn restore(
    mtm: MainThreadMarker,
    registry: Arc<Mutex<PinRegistry>>,
) -> Result<Option<u64>, String> {
    let Some(closed) = registry
        .lock()
        .map_err(|_| "贴图状态锁失效".to_string())?
        .take_closed()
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
            group: closed.group,
            id: Some(closed.id),
            frame: Some(closed.frame),
            scale: Some(closed.scale),
            alpha: Some(closed.alpha),
            rotated: Some(closed.rotated),
            click_through: None,
            hidden: None,
            content: closed.content,
        },
    )?;
    Ok(Some(id))
}

/// 启动恢复：按清单重建所有贴图窗口（主线程调用）。
/// 恢复期间暂停逐条写清单（避免半份清单落盘），全部建完后再按完整状态落盘一次。
pub fn restore_manifest(
    mtm: MainThreadMarker,
    registry: Arc<Mutex<PinRegistry>>,
    manifest: &PinManifest,
    records: Vec<(PinRecord, Vec<u8>)>,
) -> usize {
    if records.is_empty() {
        return 0;
    }
    let before = PINS.with(|pins| pins.borrow().len());
    reserve_ids(
        records
            .iter()
            .map(|(record, _)| record.id)
            .max()
            .unwrap_or(0),
    );
    with_persist_suppressed(|| {
        for (record, bytes) in &records {
            let hidden = record
                .group
                .as_deref()
                .is_some_and(|group| manifest.hidden_groups.iter().any(|item| item == group));
            let request = PinRequest {
                bytes: bytes.clone(),
                x: Some(record.x),
                y: Some(record.y),
                source_text: record.source_text.clone(),
                group: record.group.clone(),
                id: Some(record.id),
                frame: Some(Rect::new(record.x, record.y, record.w, record.h)),
                scale: Some(record.scale),
                alpha: Some(record.alpha),
                rotated: Some(record.rotated),
                click_through: Some(record.click_through),
                hidden: Some(hidden),
                content: record.content.clone(),
            };
            if let Err(error) = create(mtm, Arc::clone(&registry), request) {
                eprintln!("yilan: 恢复贴图 {} 失败：{error}", record.id);
            }
        }
        if let Ok(mut pins) = registry.lock() {
            for group in &manifest.hidden_groups {
                pins.set_group_hidden(group, true);
            }
        }
    });
    let after = PINS.with(|pins| pins.borrow().len());
    persist();
    after - before
}

/// 切换一张贴图的鼠标穿透态（右键 / 热键 / 面板命令共用）。
pub fn set_click_through(id: u64, enabled: bool) -> bool {
    let present = PINS.with(|pins| pins.borrow().iter().any(|entry| entry.id == id));
    if !present {
        return false;
    }
    with_entry(id, |entry| {
        entry.click_through = enabled;
        entry.panel.setIgnoresMouseEvents(enabled);
        let registry = entry.view.ivars().registry.clone();
        if let Ok(mut pins) = registry.lock() {
            pins.set_click_through(id, enabled);
        };
    });
    persist();
    true
}

/// 把所有穿透贴图找回普通态（⌃⇧V 热键）；返回找回的张数。
pub fn release_click_through() -> usize {
    let ids: Vec<u64> = PINS.with(|pins| {
        pins.borrow()
            .iter()
            .filter(|entry| entry.click_through)
            .map(|entry| entry.id)
            .collect()
    });
    for id in &ids {
        with_entry(*id, |entry| {
            entry.click_through = false;
            entry.panel.setIgnoresMouseEvents(false);
        });
    }
    if !ids.is_empty() {
        if let Some(registry) = registry() {
            if let Ok(mut pins) = registry.lock() {
                pins.release_click_through();
            }
        }
        persist();
    }
    ids.len()
}

fn registry() -> Option<Arc<Mutex<PinRegistry>>> {
    REGISTRY.with(|slot| slot.borrow().clone())
}

/// 分组显隐：同组贴图一起 orderOut / orderFront；返回状态是否变化。
pub fn set_group_hidden(group: &str, hidden: bool) -> bool {
    let Some(registry) = registry() else {
        return false;
    };
    let Ok(mut pins) = registry.lock() else {
        return false;
    };
    let changed = pins.set_group_hidden(group, hidden);
    let global_hidden = pins.is_hidden();
    drop(pins);
    if !changed {
        return false;
    }
    PINS.with(|entries| {
        for entry in entries.borrow().iter() {
            if entry.group.as_deref() != Some(group) {
                continue;
            }
            if hidden {
                entry.panel.orderOut(None);
            } else if !global_hidden {
                entry.panel.orderFrontRegardless();
            }
        }
    });
    persist();
    true
}

/// 分组关闭：同组贴图一起关闭进恢复池；返回关闭张数。
pub fn close_group(group: &str) -> usize {
    let ids: Vec<u64> = PINS.with(|pins| {
        pins.borrow()
            .iter()
            .filter(|entry| entry.group.as_deref() == Some(group))
            .map(|entry| entry.id)
            .collect()
    });
    for id in &ids {
        close(*id);
    }
    if ids.is_empty() {
        if let Some(registry) = registry() {
            if let Ok(mut pins) = registry.lock() {
                pins.close_group(group);
            }
        }
    }
    ids.len()
}

/// 贴图内再标注：空格 → 隐藏本贴图 + 打开覆盖层风格的标注窗（复用 Overlay.svelte）。
fn open_edit(id: u64) {
    let Some((frame, scale)) = PINS.with(|pins| {
        pins.borrow()
            .iter()
            .find(|entry| entry.id == id)
            .map(|entry| {
                let ratio = if entry.frame.size.width > 0.0 {
                    f64::from(entry.current.width) / entry.frame.size.width
                } else {
                    screen_scale()
                };
                (appkit_to_cg(entry.frame), ratio)
            })
    }) else {
        return;
    };
    let Some(app) = APP.get() else {
        eprintln!("yilan: 贴图再标注不可用：未注入 AppHandle");
        return;
    };
    if !begin_edit(id) {
        return;
    }
    if let Err(error) = super::overlay::present_pin_edit(app, id, &frame, scale) {
        eprintln!("yilan: 打开贴图再标注窗失败：{error}");
        end_edit(id);
    }
}

/// 进入编辑：隐藏贴图面板（否则 screenSaver 层级会盖住标注窗）。
pub fn begin_edit(id: u64) -> bool {
    let mut opened = false;
    with_entry(id, |entry| {
        if !entry.editing {
            entry.editing = true;
            entry.panel.orderOut(None);
            opened = true;
        }
    });
    opened
}

/// 结束编辑：恢复贴图显示（遵守全局隐藏 / 分组隐藏态）。
pub fn end_edit(id: u64) {
    with_entry(id, |entry| {
        if !entry.editing {
            return;
        }
        entry.editing = false;
        let registry = entry.view.ivars().registry.clone();
        let visible = registry
            .lock()
            .map(|pins| {
                !pins.is_hidden()
                    && !entry
                        .group
                        .as_deref()
                        .is_some_and(|group| pins.group_hidden(group))
            })
            .unwrap_or(false);
        if visible {
            entry.panel.orderFrontRegardless();
        }
    });
}

/// 覆盖层窗口被统一关掉（取消 / 新会话）时，把仍在编辑态的贴图恢复显示。
pub fn end_all_edits() {
    let ids: Vec<u64> = PINS.with(|pins| {
        pins.borrow()
            .iter()
            .filter(|entry| entry.editing)
            .map(|entry| entry.id)
            .collect()
    });
    for id in ids {
        end_edit(id);
    }
}

/// 再标注窗的底图：当前位图 PNG + 像素尺寸 + 像素/点比例。
pub fn edit_backdrop(id: u64) -> Result<(Vec<u8>, u32, u32, f64), String> {
    let Some((buffer, scale)) = PINS.with(|pins| {
        pins.borrow()
            .iter()
            .find(|entry| entry.id == id)
            .map(|entry| {
                let ratio = if entry.frame.size.width > 0.0 {
                    f64::from(entry.current.width) / entry.frame.size.width
                } else {
                    screen_scale()
                };
                (entry.current.clone(), ratio)
            })
    }) else {
        return Err("贴图不存在或已被关闭".to_string());
    };
    let png = pin_store::encode_png(&buffer)?;
    Ok((png, buffer.width, buffer.height, scale))
}

/// 再标注窗「完成」：压平后的 PNG 写回贴图（位图 / 当前图片文件 / 清单）。
pub fn apply_edit(id: u64, png: &[u8]) -> Result<(), String> {
    let decoded =
        image::load_from_memory(png).map_err(|error| format!("解码编辑结果失败：{error}"))?;
    let rgba = decoded.to_rgba8();
    let buffer = RgbaBuffer::new(rgba.width(), rgba.height(), rgba.into_raw());
    if buffer.is_empty() {
        return Err("编辑结果尺寸为 0".to_string());
    }
    let image = ns_image(&buffer)?;
    let mut found = false;
    with_entry(id, |entry| {
        found = true;
        let ratio = if entry.current.width > 0 {
            entry.frame.size.width / f64::from(entry.current.width)
        } else {
            screen_scale().recip()
        };
        let width = f64::from(buffer.width) * ratio;
        let height = f64::from(buffer.height) * ratio;
        // 以左上角为锚（AppKit 原点在左下，高度变化时改 origin.y 保持顶边不动）。
        let frame = NSRect {
            origin: NSPoint {
                x: entry.frame.origin.x,
                y: entry.frame.origin.y + entry.frame.size.height - height,
            },
            size: NSSize { width, height },
        };
        entry.panel.setFrame_display(frame, true);
        entry.frame = frame;
        entry.view.setFrame(content_rect(frame.size));
        entry.view.setImage(Some(&image));
        entry.original = buffer.clone();
        entry.current = buffer.clone();
        entry.rotated = 0;
        entry.editing = false;
        save_entry_image(entry);
        let registry = entry.view.ivars().registry.clone();
        let visible = registry
            .lock()
            .map(|pins| {
                !pins.is_hidden()
                    && !entry
                        .group
                        .as_deref()
                        .is_some_and(|group| pins.group_hidden(group))
            })
            .unwrap_or(false);
        if visible {
            entry.panel.orderFrontRegardless();
        }
        sync_geometry(entry);
    });
    if !found {
        return Err("贴图不存在或已被关闭".to_string());
    }
    Ok(())
}

/// 写当前位图到 `pins/pin-<id>.png`。
pub(crate) fn save_entry_image(entry: &PinEntry) {
    let Some(store) = pin_store::store() else {
        return;
    };
    if let Err(error) = store.write_image(entry.id, &entry.current) {
        eprintln!("yilan: 贴图图片持久化失败（id={}）：{error}", entry.id);
    }
}

fn remove_persisted_image(id: u64) {
    if let Some(store) = pin_store::store() {
        store.remove_image_file(&pin_store::image_relative(id));
    }
}

/// 把当前在屏贴图状态写成清单（每次几何 / 透明度 / 分组 / 穿透 / 增删后调用）。
pub(crate) fn persist() {
    if PERSIST_SUPPRESSED.with(|cell| cell.get() > 0) {
        return;
    }
    let Some(store) = pin_store::store() else {
        return;
    };
    let records: Vec<PinRecord> = PINS.with(|pins| {
        pins.borrow()
            .iter()
            .map(|entry| {
                let frame = appkit_to_cg(entry.frame);
                PinRecord {
                    id: entry.id,
                    image: pin_store::image_relative(entry.id),
                    x: frame.x,
                    y: frame.y,
                    w: frame.w,
                    h: frame.h,
                    scale: entry.scale,
                    alpha: entry.alpha,
                    rotated: entry.rotated % 4,
                    group: entry.group.clone(),
                    click_through: entry.click_through,
                    source_text: entry.source_text.clone(),
                    content: entry.content.clone(),
                }
            })
            .collect()
    });
    let hidden_groups = registry()
        .and_then(|registry| registry.lock().ok().map(|pins| pins.hidden_groups()))
        .unwrap_or_default();
    let manifest = PinManifest {
        version: PIN_MANIFEST_VERSION,
        pins: records,
        hidden_groups,
    };
    if let Err(error) = store.save_manifest(&manifest) {
        eprintln!("yilan: 贴图清单持久化失败：{error}");
    }
}

fn with_persist_suppressed(action: impl FnOnce()) {
    PERSIST_SUPPRESSED.with(|cell| cell.set(cell.get() + 1));
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(action));
    PERSIST_SUPPRESSED.with(|cell| cell.set(cell.get().saturating_sub(1)));
    if let Err(payload) = result {
        std::panic::resume_unwind(payload);
    }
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
        PinCommand::CopyImage => copy_image(id),
        PinCommand::Save => save_image(id),
        PinCommand::Zoom(ratio) => with_entry(id, |entry| zoom_center(entry, ratio)),
        PinCommand::Alpha(steps) => adjust_alpha_for(id, steps),
        PinCommand::Transform(kind) => with_entry(id, |entry| transform(entry, kind)),
        PinCommand::Edit => open_edit(id),
    }
}

/// 右键菜单快照（类型 / 尺寸 / 分组 / 穿透态 / 来源文本存在性）→ 纯逻辑菜单规格。
pub(crate) fn menu_spec(id: u64) -> Option<super::pin_menu::PinMenuSpec> {
    PINS.with(|pins| {
        let pins = pins.borrow();
        let entry = pins.iter().find(|entry| entry.id == id)?;
        let kind_label = match &entry.content {
            PinContent::Image => "图片贴图",
            PinContent::Text { .. } => "文本贴图",
            PinContent::File { .. } => "文件贴图",
            PinContent::Color { .. } => "颜色贴图",
        };
        let width = entry.frame.size.width.round().max(0.0) as u32;
        let height = entry.frame.size.height.round().max(0.0) as u32;
        let has_source = entry
            .source_text
            .as_deref()
            .is_some_and(|text| !text.trim().is_empty());
        // M24 D10：禁用态跟随当前缩放（到上下限）+ 是否有可恢复贴图。
        let has_recoverable = entry
            .view
            .ivars()
            .registry
            .lock()
            .map(|pins| !pins.recently_closed().is_empty())
            .unwrap_or(false);
        Some(super::pin_menu::build_menu(
            kind_label,
            id,
            width,
            height,
            entry.group.as_deref(),
            entry.click_through,
            has_source,
            entry.scale,
            has_recoverable,
        ))
    })
}

fn group_of(id: u64) -> Option<String> {
    PINS.with(|pins| {
        pins.borrow()
            .iter()
            .find(|entry| entry.id == id)
            .and_then(|entry| entry.group.clone())
    })
}

/// 菜单 target 回传的动作：与键盘（pin_keys）和面板命令共用同一批实现。
pub(crate) fn run_menu_action(id: u64, action: super::pin_menu::PinMenuAction) {
    use super::pin_menu::PinMenuAction;
    match action {
        PinMenuAction::CopySource => apply(id, PinCommand::CopySource),
        PinMenuAction::CopyImage => apply(id, PinCommand::CopyImage),
        PinMenuAction::Save => apply(id, PinCommand::Save),
        PinMenuAction::Edit => apply(id, PinCommand::Edit),
        PinMenuAction::ToggleClickThrough => {
            let current = PINS.with(|pins| {
                pins.borrow()
                    .iter()
                    .find(|entry| entry.id == id)
                    .map(|entry| entry.click_through)
                    .unwrap_or(false)
            });
            set_click_through(id, !current);
        }
        PinMenuAction::ZoomIn => apply(id, PinCommand::Zoom(PIN_KEY_ZOOM_STEP)),
        PinMenuAction::ZoomOut => apply(id, PinCommand::Zoom(1.0 / PIN_KEY_ZOOM_STEP)),
        PinMenuAction::Alpha(steps) => adjust_alpha_for(id, steps),
        PinMenuAction::Reset => apply(id, PinCommand::Reset),
        PinMenuAction::RestorePin => restore_last_closed(id),
        PinMenuAction::Transform(kind) => apply(id, PinCommand::Transform(kind)),
        PinMenuAction::HideGroup => {
            if let Some(group) = group_of(id) {
                set_group_hidden(&group, true);
            }
        }
        PinMenuAction::CloseGroup => {
            if let Some(group) = group_of(id) {
                close_group(&group);
            }
        }
        PinMenuAction::Close => close(id),
        PinMenuAction::Destroy => destroy(id),
    }
}

/// M24 D10：右键菜单「恢复已关闭贴图」——与 ⌃⇧V 热键同实现（恢复池取最近一张）。
fn restore_last_closed(id: u64) {
    // 先 clone registry 并结束 PINS 借用：restore → create 会再次借用 PINS。
    let registry = PINS.with(|pins| {
        pins.borrow()
            .iter()
            .find(|entry| entry.id == id)
            .map(|entry| entry.view.ivars().registry.clone())
    });
    let Some(registry) = registry else {
        return;
    };
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    match restore(mtm, registry) {
        Ok(Some(restored)) => eprintln!("yilan: 右键菜单恢复贴图 #{restored}"),
        Ok(None) => {}
        Err(error) => eprintln!("yilan: 右键菜单恢复贴图失败：{error}"),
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

/// 当前展示位图 → PNG 字节（⌘C 复制图像 / ⌘S 保存共用）。
fn encode_png(buffer: &RgbaBuffer) -> Result<Vec<u8>, String> {
    let rgba = image::RgbaImage::from_raw(buffer.width, buffer.height, buffer.pixels.clone())
        .ok_or_else(|| "贴图位图尺寸不匹配".to_string())?;
    let mut png = Vec::new();
    image::DynamicImage::ImageRgba8(rgba)
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .map_err(|error| format!("编码贴图失败：{error}"))?;
    Ok(png)
}

/// M23 B11：⌘C 把当前位图写入系统图像剪贴板（PNG UTI）。
fn copy_image(id: u64) {
    let buffer = PINS.with(|pins| {
        pins.borrow()
            .iter()
            .find(|entry| entry.id == id)
            .map(|entry| entry.current.clone())
    });
    let Some(buffer) = buffer else {
        return;
    };
    let png = match encode_png(&buffer) {
        Ok(png) => png,
        Err(error) => {
            eprintln!("yilan: 贴图复制图像编码失败 {error}");
            return;
        }
    };
    let Some(port) = CLIPBOARD.get() else {
        eprintln!("yilan: 贴图复制图像失败（剪贴板端口未注入）");
        return;
    };
    if let Err(error) = port.write_image(&png, super::export::PNG_UTI) {
        eprintln!("yilan: 贴图复制图像失败 {error}");
    }
}

/// M23 B11：⌘S 保存——复用截图保存路径（保存目录 / 命名模板 / 当前格式 / 输出预设）。
fn save_image(id: u64) {
    let current = PINS.with(|pins| {
        pins.borrow()
            .iter()
            .find(|entry| entry.id == id)
            .map(|entry| (entry.current.clone(), entry.scale))
    });
    let Some((buffer, scale)) = current else {
        return;
    };
    let png = match encode_png(&buffer) {
        Ok(png) => png,
        Err(error) => {
            eprintln!("yilan: 贴图保存编码失败 {error}");
            return;
        }
    };
    let snip = crate::settings::SettingsStore::new().current().snip;
    match super::export::save_selection_output(
        &png,
        scale,
        &snip,
        None,
        super::export::now_ms(),
        None,
    ) {
        Ok(exported) => eprintln!("yilan: 贴图已保存 path={:?}", exported.path),
        Err(error) => eprintln!("yilan: 贴图保存失败 {error}"),
    }
}

pub(crate) fn sync_geometry(entry: &mut PinEntry) {
    let cg = appkit_to_cg(entry.frame);
    if let Ok(mut pins) = entry.view.ivars().registry.lock() {
        if let Some(pin) = pins.pins_mut().iter_mut().find(|pin| pin.id == entry.id) {
            pin.frame = cg;
            pin.scale = entry.scale;
            pin.alpha = entry.alpha;
            pin.rotated = entry.rotated;
            pin.click_through = entry.click_through;
        }
    }
    persist();
}
