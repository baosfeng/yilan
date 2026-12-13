//! macOS 原生截图覆盖层：每屏一个 NSPanel + NSView 自绘（不走 Tauri 窗口）。
//!
//! 四件套（契约 §1.5）：borderless + nonactivatingPanel、level = screenSaver、
//! canJoinAllSpaces + fullScreenAuxiliary + stationary、canBecomeKey；
//! 首帧 alpha 0.01 上屏，80ms 后淡入。标注工具条下一轮做。
//!
//! 已知问题（真机实测 2026-12-13，待下一轮定位）：面板能上屏（窗口列表可见 layer=1000、
//! alpha=1、bounds=1512x982，窗口 backgroundColor 也确实显示），`drawRect:` 被调用且
//! frame / visibleRect / NSGraphicsContext 都正常，但 NSRectFill / CGContextFillRect /
//! NSBezierPath.fill 画出的内容都不上屏，合成鼠标事件也收不到（mouseDown 不触发）。
//! 已排除：窗口层级（floating 与 screenSaver 都试）、首帧 alpha 0.01（直接 1.0 也无效）、
//! contentView 身份（确认是本类）、wantsLayer、强制 setNeedsDisplay + displayIfNeeded。
//! 绘制代码按契约保留，待定位后再接标注与键位分发。

use std::cell::RefCell;
use std::sync::Arc;
use std::time::Duration;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{define_class, msg_send, DefinedClass, MainThreadMarker, MainThreadOnly, Message};
use objc2_app_kit::{
    NSBackingStoreType, NSBezierPath, NSColor, NSEvent, NSFont, NSPanel, NSScreenSaverWindowLevel,
    NSStringDrawing, NSView, NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_foundation::{NSMutableDictionary, NSPoint, NSRect, NSSize, NSString};
use tauri::AppHandle;

use yilan_platform::snip::{DisplayInfo, SnipRect};

use super::SnipState;

thread_local! {
    static PANELS: RefCell<Vec<Retained<OverlayPanel>>> = const { RefCell::new(Vec::new()) };
}

#[derive(Default)]
struct DragState {
    start: Option<NSPoint>,
    current: Option<NSPoint>,
}

struct OverlayIvars {
    state: Arc<SnipState>,
    display: DisplayInfo,
    session_id: String,
    drag: RefCell<DragState>,
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "YilanSnipOverlayView"]
    #[ivars = OverlayIvars]
    struct OverlayView;

    impl OverlayView {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty: NSRect) {
            paint(self);
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            if let Some(window) = self.window() {
                window.makeKeyWindow();
            }
            let point = local_point(self, event);
            {
                let mut drag = self.ivars().drag.borrow_mut();
                drag.start = Some(point);
                drag.current = Some(point);
            }
            self.setNeedsDisplay(true);
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            let point = local_point(self, event);
            {
                let mut drag = self.ivars().drag.borrow_mut();
                if drag.start.is_some() {
                    drag.current = Some(point);
                }
            }
            self.setNeedsDisplay(true);
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, _event: &NSEvent) {
            self.setNeedsDisplay(true);
        }

        #[unsafe(method(rightMouseDown:))]
        fn right_mouse_down(&self, _event: &NSEvent) {
            cancel(self);
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            match event.keyCode() {
                53 => cancel(self),
                36 | 76 => confirm(self),
                _ => {}
            }
        }
    }
);

define_class!(
    #[unsafe(super(NSPanel))]
    #[thread_kind = MainThreadOnly]
    #[name = "YilanSnipOverlayPanel"]
    struct OverlayPanel;

    impl OverlayPanel {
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

impl OverlayView {
    fn create(mtm: MainThreadMarker, ivars: OverlayIvars, frame: NSRect) -> Retained<Self> {
        let allocated = mtm.alloc::<Self>().set_ivars(ivars);
        let view: Retained<Self> = unsafe { msg_send![super(allocated), initWithFrame: frame] };
        view
    }

    fn local_selection(&self) -> Option<SnipRect> {
        let drag = self.ivars().drag.borrow();
        let (start, current) = match (drag.start, drag.current) {
            (Some(start), Some(current)) => (start, current),
            _ => return None,
        };
        let rect = SnipRect::from_corners(start.x, start.y, current.x, current.y);
        (rect.w >= 1.0 && rect.h >= 1.0).then_some(rect)
    }
}

impl OverlayPanel {
    fn create(mtm: MainThreadMarker, frame: NSRect, view: &OverlayView) -> Retained<Self> {
        let style = NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel;
        let allocated = mtm.alloc::<Self>().set_ivars(());
        let panel: Retained<Self> = unsafe {
            msg_send![
                super(allocated),
                initWithContentRect: frame,
                styleMask: style,
                backing: NSBackingStoreType::Buffered,
                defer: false
            ]
        };
        panel.setLevel(NSScreenSaverWindowLevel);
        panel.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::Stationary,
        );
        panel.setOpaque(false);
        panel.setBackgroundColor(Some(&NSColor::clearColor()));
        panel.setContentView(Some(view));
        panel.setIgnoresMouseEvents(false);
        panel.makeFirstResponder(Some(view));
        panel.setAlphaValue(0.01);
        panel
    }
}
/// 上屏：把每块屏的覆盖层挂到主线程（命令/热键可能在任意线程调用）。
pub fn present(state: Arc<SnipState>, displays: Vec<DisplayInfo>) {
    let app = state.app().clone();
    let fade_app = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Err(error) = build(&state, &displays) {
            eprintln!("yilan: 创建截图覆盖层失败：{error}");
            return;
        }
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(80));
            let _ = fade_app.run_on_main_thread(fade_in);
        });
    });
}

/// 撤下全部覆盖层（非阻塞；主线程事件循环里执行）。
pub fn close_all(app: &AppHandle) {
    let _ = app.run_on_main_thread(close_all_now);
}

/// 撤下并等到真正移除：抓屏前必须用它，否则覆盖层会被截进图里。
pub fn close_all_blocking(app: &AppHandle) {
    if MainThreadMarker::new().is_some() {
        close_all_now();
        return;
    }
    let (sender, receiver) = std::sync::mpsc::channel();
    let dispatched = app.run_on_main_thread(move || {
        close_all_now();
        let _ = sender.send(());
    });
    if dispatched.is_ok() {
        let _ = receiver.recv_timeout(Duration::from_millis(800));
    }
}

fn close_all_now() {
    PANELS.with(|panels| {
        let drained: Vec<Retained<OverlayPanel>> = panels.borrow_mut().drain(..).collect();
        for panel in drained {
            panel.orderOut(None);
            panel.setContentView(None);
        }
    });
}

fn fade_in() {
    PANELS.with(|panels| {
        for panel in panels.borrow().iter() {
            panel.setAlphaValue(1.0);
            if let Some(content) = panel.contentView() {
                content.setNeedsDisplay(true);
            }
            panel.displayIfNeeded();
        }
    });
}

fn build(state: &Arc<SnipState>, displays: &[DisplayInfo]) -> Result<(), String> {
    let mtm = MainThreadMarker::new().ok_or_else(|| "不在主线程，无法创建 NSPanel".to_string())?;
    let session_id = state
        .session_id()
        .ok_or_else(|| "没有进行中的截图会话".to_string())?;
    let primary_height = yilan_platform::snip::primary_display_height();
    close_all_now();
    for display in displays {
        let ivars = OverlayIvars {
            state: Arc::clone(state),
            display: *display,
            session_id: session_id.clone(),
            drag: RefCell::new(DragState::default()),
        };
        let view_frame = rect(0.0, 0.0, display.frame.w, display.frame.h);
        let view = OverlayView::create(mtm, ivars, view_frame);
        let frame = appkit_frame(display, primary_height);
        let panel = OverlayPanel::create(mtm, frame, &view);
        panel.makeKeyAndOrderFront(None);
        panel.orderFrontRegardless();
        PANELS.with(|panels| panels.borrow_mut().push(panel));
    }
    Ok(())
}

/// CG 左上原点 → AppKit 左下原点（主屏高度翻转）。
fn appkit_frame(display: &DisplayInfo, primary_height: f64) -> NSRect {
    let y = primary_height - display.frame.y - display.frame.h;
    rect(display.frame.x, y, display.frame.w, display.frame.h)
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect {
        origin: NSPoint { x, y },
        size: NSSize {
            width: w,
            height: h,
        },
    }
}

fn local_point(view: &OverlayView, event: &NSEvent) -> NSPoint {
    let point = event.locationInWindow();
    view.convertPoint_fromView(point, None)
}

fn as_any<T: Message>(value: &T) -> &AnyObject {
    unsafe { &*(value as *const T).cast::<AnyObject>() }
}

fn paint(view: &OverlayView) {
    let bounds = view.bounds();
    let selection = view.local_selection();
    let dim = NSColor::colorWithSRGBRed_green_blue_alpha(0.0, 0.0, 0.0, 0.45);
    dim.setFill();
    match selection {
        None => objc2_app_kit::NSRectFill(bounds),
        Some(selection) => {
            // 只画选区外四条带：选区留空，实时桌面直接透出来（不用清屏合成）。
            let width = bounds.size.width;
            let height = bounds.size.height;
            objc2_app_kit::NSRectFill(rect(0.0, 0.0, width, selection.y));
            objc2_app_kit::NSRectFill(rect(
                0.0,
                selection.y + selection.h,
                width,
                (height - selection.y - selection.h).max(0.0),
            ));
            objc2_app_kit::NSRectFill(rect(0.0, selection.y, selection.x, selection.h));
            objc2_app_kit::NSRectFill(rect(
                selection.x + selection.w,
                selection.y,
                (width - selection.x - selection.w).max(0.0),
                selection.h,
            ));
        }
    }
    if let Some(selection) = selection {
        draw_border(selection);
        draw_label(selection, bounds);
    }
}

fn draw_border(selection: SnipRect) {
    let color = NSColor::colorWithSRGBRed_green_blue_alpha(1.0, 1.0, 1.0, 0.95);
    color.setFill();
    let thickness = 1.5;
    objc2_app_kit::NSRectFill(rect(
        selection.x - thickness,
        selection.y - thickness,
        selection.w + thickness * 2.0,
        thickness,
    ));
    objc2_app_kit::NSRectFill(rect(
        selection.x - thickness,
        selection.y + selection.h,
        selection.w + thickness * 2.0,
        thickness,
    ));
    objc2_app_kit::NSRectFill(rect(
        selection.x - thickness,
        selection.y,
        thickness,
        selection.h,
    ));
    objc2_app_kit::NSRectFill(rect(
        selection.x + selection.w,
        selection.y,
        thickness,
        selection.h,
    ));
}

fn draw_label(selection: SnipRect, bounds: NSRect) {
    let text = format!(
        "{} × {}",
        selection.w.round() as i64,
        selection.h.round() as i64
    );
    let font = NSFont::systemFontOfSize(12.0);
    let color = NSColor::whiteColor();
    let attributes = NSMutableDictionary::<NSString, AnyObject>::new();
    let font_key = NSString::from_str("NSFont");
    let color_key = NSString::from_str("NSColor");
    unsafe {
        attributes.setObject_forKey(as_any(&*font), ProtocolObject::from_ref(&*font_key));
        attributes.setObject_forKey(as_any(&*color), ProtocolObject::from_ref(&*color_key));
    }
    let ns_text = NSString::from_str(&text);
    let size = unsafe { ns_text.sizeWithAttributes(Some(&attributes)) };
    let box_w = size.width + 16.0;
    let box_h = size.height + 8.0;
    let x = (selection.x + selection.w - box_w - 6.0).max(bounds.origin.x + 4.0);
    let below = selection.y + selection.h + 6.0;
    let y = if below + box_h + 4.0 <= bounds.size.height {
        below
    } else {
        (selection.y - box_h - 6.0).max(4.0)
    };
    let background =
        NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(rect(x, y, box_w, box_h), 5.0, 5.0);
    NSColor::colorWithSRGBRed_green_blue_alpha(0.0, 0.0, 0.0, 0.72).setFill();
    background.fill();
    let point = NSPoint {
        x: x + 8.0,
        y: y + 4.0,
    };
    unsafe { ns_text.drawAtPoint_withAttributes(point, Some(&attributes)) };
}

fn confirm(view: &OverlayView) {
    let Some(selection) = view.local_selection() else {
        return;
    };
    let state = Arc::clone(&view.ivars().state);
    let display = view.ivars().display;
    let session_id = view.ivars().session_id.clone();
    let global = SnipRect::new(
        display.frame.x + selection.x,
        display.frame.y + selection.y,
        selection.w,
        selection.h,
    );
    let app = state.app().clone();
    let _ = app.run_on_main_thread(move || {
        close_all_now();
        std::thread::spawn(move || {
            if let Err(error) = state.capture_region(&session_id, display.id, global) {
                state.fail_session(&session_id, &error);
            }
        });
    });
}

fn cancel(view: &OverlayView) {
    let state = Arc::clone(&view.ivars().state);
    let session_id = view.ivars().session_id.clone();
    let app = state.app().clone();
    let _ = app.run_on_main_thread(move || {
        close_all_now();
        state.cancel_session(Some(&session_id));
    });
}
