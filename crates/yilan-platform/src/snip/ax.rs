//! 控件级命中（macOS Accessibility API）。
//!
//! 口径：只对命中窗口所属 PID 的 AX 应用元素做 `AXUIElementCopyElementAtPosition`
//! （不用 system-wide：覆盖层自己的置顶窗口会挡住系统级命中）；只读白名单角色的
//! role/title/frame。无辅助功能权限、AX 失败、非白名单角色、frame 无效一律 `None`，
//! 由上层降级回窗口层。AX 消息超时 0.15s，避免异常应用拖死覆盖层。

use super::geometry::SnipRect;

/// 单次 AX 消息超时（秒）。
pub const AX_TIMEOUT_SECONDS: f32 = 0.15;
/// 控件角色白名单（显式列举；其余一律回窗口）。
pub const CONTROL_ROLES: [&str; 17] = [
    "AXButton",
    "AXLink",
    "AXTextField",
    "AXTextArea",
    "AXSearchField",
    "AXCheckBox",
    "AXRadioButton",
    "AXPopUpButton",
    "AXComboBox",
    "AXMenuButton",
    "AXMenuItem",
    "AXMenuBarItem",
    "AXRow",
    "AXCell",
    "AXOutlineRow",
    "AXTab",
    "AXSlider",
];

/// 一个可用的控件命中：角色 + 标题 + 全局 CG 点 frame。
#[derive(Clone, Debug, PartialEq)]
pub struct ControlInfo {
    pub role: String,
    pub title: String,
    pub frame: SnipRect,
}

pub fn role_allowed(role: &str) -> bool {
    CONTROL_ROLES.contains(&role)
}

/// 纯校验：权限、角色白名单、有限且至少 1pt 的 frame；任一不满足返回 None。
pub fn validate_control(
    granted: bool,
    role: &str,
    title: String,
    frame: Option<SnipRect>,
) -> Option<ControlInfo> {
    if !granted || !role_allowed(role) {
        return None;
    }
    let frame = frame?;
    if !frame.x.is_finite()
        || !frame.y.is_finite()
        || !frame.w.is_finite()
        || !frame.h.is_finite()
        || frame.w < 1.0
        || frame.h < 1.0
    {
        return None;
    }
    Some(ControlInfo {
        role: role.to_string(),
        title,
        frame,
    })
}

/// 是否已授予辅助功能权限（只读 preflight，不弹窗）。
pub fn accessibility_granted() -> bool {
    super::permission::accessibility_granted()
}

#[cfg(target_os = "macos")]
mod imp {
    use std::ffi::c_void;
    use std::ptr;

    use super::{validate_control, ControlInfo, AX_TIMEOUT_SECONDS};
    use crate::cf;
    use crate::snip::geometry::SnipRect;

    type AXUIElementRef = *const c_void;

    /// kAXValueCGPointType / kAXValueCGSizeType（AXValue.h）。
    const AX_VALUE_CGPOINT: u32 = 1;
    const AX_VALUE_CGSIZE: u32 = 2;

    #[repr(C)]
    struct CGPoint {
        x: f64,
        y: f64,
    }

    #[repr(C)]
    struct CGSize {
        width: f64,
        height: f64,
    }

    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        fn AXUIElementCreateApplication(pid: i32) -> AXUIElementRef;
        fn AXUIElementCopyElementAtPosition(
            application: AXUIElementRef,
            x: f32,
            y: f32,
            element: *mut AXUIElementRef,
        ) -> i32;
        fn AXUIElementCopyAttributeValue(
            element: AXUIElementRef,
            attribute: cf::CFStringRef,
            value: *mut cf::CFTypeRef,
        ) -> i32;
        fn AXUIElementSetMessagingTimeout(element: AXUIElementRef, timeout: f32) -> i32;
        fn AXValueGetValue(value: cf::CFTypeRef, kind: u32, value: *mut c_void) -> u8;
    }

    fn attr(element: AXUIElementRef, name: &str) -> Option<cf::CFTypeRef> {
        let key = cf::cf_string(name)?;
        let mut value: cf::CFTypeRef = ptr::null();
        let error = unsafe { AXUIElementCopyAttributeValue(element, key, &mut value) };
        cf::release(key);
        (error == 0 && !value.is_null()).then_some(value)
    }

    fn attr_string(element: AXUIElementRef, name: &str) -> String {
        let Some(value) = attr(element, name) else {
            return String::new();
        };
        let text = cf::string_value(value).unwrap_or_default();
        cf::release(value);
        text
    }

    fn position(element: AXUIElementRef) -> Option<CGPoint> {
        let value = attr(element, "AXPosition")?;
        let mut out = CGPoint { x: 0.0, y: 0.0 };
        let ok =
            unsafe { AXValueGetValue(value, AX_VALUE_CGPOINT, (&mut out as *mut CGPoint).cast()) };
        cf::release(value);
        (ok != 0).then_some(out)
    }

    fn size(element: AXUIElementRef) -> Option<CGSize> {
        let value = attr(element, "AXSize")?;
        let mut out = CGSize {
            width: 0.0,
            height: 0.0,
        };
        let ok =
            unsafe { AXValueGetValue(value, AX_VALUE_CGSIZE, (&mut out as *mut CGSize).cast()) };
        cf::release(value);
        (ok != 0).then_some(out)
    }

    fn title_of(element: AXUIElementRef) -> String {
        let title = attr_string(element, "AXTitle");
        if !title.is_empty() {
            return title;
        }
        let description = attr_string(element, "AXDescription");
        if !description.is_empty() {
            return description;
        }
        // 输入框 / 文本域的当前内容（只在白名单角色上读）。
        attr_string(element, "AXValue")
    }

    pub fn control_at_point(point: (f64, f64), pid: i32) -> Option<ControlInfo> {
        let granted = super::accessibility_granted();
        if !granted || pid <= 0 || pid == std::process::id() as i32 {
            return None;
        }
        if !point.0.is_finite() || !point.1.is_finite() {
            return None;
        }
        let application = unsafe { AXUIElementCreateApplication(pid) };
        if application.is_null() {
            return None;
        }
        unsafe { AXUIElementSetMessagingTimeout(application, AX_TIMEOUT_SECONDS) };
        let mut element: AXUIElementRef = ptr::null();
        let error = unsafe {
            AXUIElementCopyElementAtPosition(
                application,
                point.0 as f32,
                point.1 as f32,
                &mut element,
            )
        };
        if error != 0 || element.is_null() {
            cf::release(application);
            return None;
        }
        unsafe { AXUIElementSetMessagingTimeout(element, AX_TIMEOUT_SECONDS) };
        let role = attr_string(element, "AXRole");
        let result = if !super::role_allowed(&role) {
            None
        } else {
            let title = title_of(element);
            let frame = match (position(element), size(element)) {
                (Some(origin), Some(extent)) => Some(SnipRect::new(
                    origin.x,
                    origin.y,
                    extent.width,
                    extent.height,
                )),
                _ => None,
            };
            validate_control(granted, &role, title, frame)
        };
        cf::release(element);
        cf::release(application);
        result
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    use super::ControlInfo;

    pub fn control_at_point(_point: (f64, f64), _pid: i32) -> Option<ControlInfo> {
        None
    }
}

/// 全局屏幕点 + 窗口所属 PID → 控件信息；非 macOS / 无权限恒 None。
pub fn control_at_point(point: (f64, f64), pid: i32) -> Option<ControlInfo> {
    imp::control_at_point(point, pid)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame() -> SnipRect {
        SnipRect::new(100.0, 120.0, 80.0, 24.0)
    }

    #[test]
    fn whitelist_is_explicit() {
        assert!(role_allowed("AXButton"));
        assert!(role_allowed("AXTextField"));
        assert!(role_allowed("AXRow"));
        assert!(!role_allowed("AXGroup"));
        assert!(!role_allowed("AXStaticText"));
        assert!(!role_allowed("AXWindow"));
        assert!(!role_allowed(""));
    }

    #[test]
    fn validate_rejects_missing_permission_unknown_role_and_bad_frame() {
        assert_eq!(
            validate_control(false, "AXButton", "OK".into(), Some(frame())),
            None,
            "无权限必须降级"
        );
        assert_eq!(
            validate_control(true, "AXGroup", "x".into(), Some(frame())),
            None
        );
        assert_eq!(validate_control(true, "AXButton", "x".into(), None), None);
        assert_eq!(
            validate_control(
                true,
                "AXButton",
                "x".into(),
                Some(SnipRect::new(f64::NAN, 0.0, 10.0, 10.0))
            ),
            None
        );
        assert_eq!(
            validate_control(
                true,
                "AXButton",
                "x".into(),
                Some(SnipRect::new(0.0, 0.0, 0.5, 10.0))
            ),
            None
        );
    }

    #[test]
    fn validate_accepts_whitelisted_control() {
        let info =
            validate_control(true, "AXButton", "发送".into(), Some(frame())).expect("白名单控件");
        assert_eq!(info.role, "AXButton");
        assert_eq!(info.title, "发送");
        assert_eq!(info.frame, frame());
    }

    #[test]
    fn probe_degrades_without_permission_and_never_panics() {
        if !accessibility_granted() {
            assert_eq!(control_at_point((50.0, 50.0), 1), None);
        }
        // 无效 PID / 非有限坐标直接 None；未授权或已授权都不应 panic。
        assert_eq!(control_at_point((10.0, 10.0), 0), None);
        assert_eq!(control_at_point((10.0, 10.0), -1), None);
        assert_eq!(control_at_point((f64::NAN, 10.0), 1), None);
    }
}
