//! 原生 NSMenu 右键菜单（AppKit；仅 macOS）：把 `pin_menu::PinMenuSpec` 画成 NSMenu，
//! 菜单项动作经 target/action 回传给 `pin_window::run_menu_action`（与键盘/面板同实现）。

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, Sel};
use objc2::{define_class, sel, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameDarkAqua, NSEvent,
    NSEventModifierFlags, NSMenu, NSMenuItem, NSView,
};
use objc2_foundation::NSString;

use super::pin_menu::{action_from_tag, PinMenuItem, PinMenuRow};
use super::pin_window::{menu_spec, run_menu_action, PinView};

struct PinMenuIvars {
    id: u64,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "YilanPinMenuTarget"]
    #[ivars = PinMenuIvars]
    struct PinMenuTarget;

    impl PinMenuTarget {
        #[unsafe(method(pinMenuAction:))]
        fn action(&self, sender: &NSMenuItem) {
            let id = self.ivars().id;
            if let Some(action) = action_from_tag(sender.tag()) {
                run_menu_action(id, action);
            }
        }
    }
);

fn new_target(mtm: MainThreadMarker, id: u64) -> Retained<PinMenuTarget> {
    let allocated = mtm.alloc::<PinMenuTarget>().set_ivars(PinMenuIvars { id });
    unsafe { objc2::msg_send![super(allocated), init] }
}

fn mask_of(item: &PinMenuItem) -> NSEventModifierFlags {
    let mut mask = NSEventModifierFlags::empty();
    if item.command {
        mask |= NSEventModifierFlags::Command;
    }
    if item.shift {
        mask |= NSEventModifierFlags::Shift;
    }
    if item.control {
        mask |= NSEventModifierFlags::Control;
    }
    mask
}

/// 一行 → NSMenuItem（分隔线 / 禁用标题 / 可点项）。
fn make_item(
    mtm: MainThreadMarker,
    row: &PinMenuRow,
    selector: Sel,
    target: &AnyObject,
) -> Retained<NSMenuItem> {
    match row {
        PinMenuRow::Separator => NSMenuItem::separatorItem(mtm),
        PinMenuRow::Header(text) => {
            let title = NSString::from_str(text);
            let empty = NSString::from_str("");
            let item = unsafe {
                NSMenuItem::initWithTitle_action_keyEquivalent(mtm.alloc(), &title, None, &empty)
            };
            item.setEnabled(false);
            item
        }
        PinMenuRow::Item(entry) => {
            let title = NSString::from_str(&entry.label);
            let key = NSString::from_str(entry.key);
            let item = unsafe {
                NSMenuItem::initWithTitle_action_keyEquivalent(
                    mtm.alloc(),
                    &title,
                    Some(selector),
                    &key,
                )
            };
            // SAFETY: target 是本函数栈上保活的 PinMenuTarget，弹出期间不释放。
            unsafe { item.setTarget(Some(target)) };
            item.setTag(entry.action.tag());
            item.setEnabled(entry.enabled);
            if !entry.key.is_empty() {
                item.setKeyEquivalentModifierMask(mask_of(entry));
            }
            item
        }
    }
}

/// 在贴图视图上弹出右键菜单（`rightMouseDown:` 调用；同步阻塞到用户选择或关闭）。
///
/// 原型 `.pin-ctx` 的结构（头部 / 分组小标题 / 分隔线 / 菜单项）由 `pin_menu::build_menu` 给出；
/// 原生 NSMenu 的快捷键列只展示真实可用的快捷键等价物（⌘⇧C / Space / ⌃− / ⌃+ / 1–6 / ⌘W）。
pub(crate) fn show_context_menu(id: u64, view: &PinView, event: &NSEvent) {
    let Some(spec) = menu_spec(id) else {
        return;
    };
    let Some(mtm) = MainThreadMarker::new() else {
        eprintln!("yilan: 贴图右键菜单不在主线程，忽略");
        return;
    };
    // target 必须在弹出期间保活（NSMenuItem.target 不持有对象）。
    let target = new_target(mtm, id);
    let target_obj: &AnyObject =
        unsafe { &*(&*target as *const PinMenuTarget as *const AnyObject) };
    let title = NSString::from_str("");
    let menu = NSMenu::initWithTitle(mtm.alloc::<NSMenu>(), &title);
    menu.setAutoenablesItems(false);
    // 原型贴图右键菜单是深色 HUD（.rd-snip .pin-ctx --hud-* 在浅/深主题下均深色）；
    // 原生菜单跟随系统外观，这里显式指定 DarkAqua 与原型一致。
    let dark_name = unsafe { NSAppearanceNameDarkAqua };
    let appearance = NSAppearance::appearanceNamed(dark_name);
    menu.setAppearance(appearance.as_deref());
    let selector = sel!(pinMenuAction:);
    for row in &spec.rows {
        let item = make_item(mtm, row, selector, target_obj);
        menu.addItem(&item);
    }
    let view_ns: &NSView = view;
    NSMenu::popUpContextMenu_withEvent_forView(&menu, event, view_ns);
}
