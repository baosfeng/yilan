//! 屏幕录制权限（TCC）：preflight 与 request 分离，深链进系统设置。
//!
//! 启动路径只调 preflight；request 只挂在用户显式操作上（M6 契约 §1.2）。

/// 系统设置「屏幕录制」深链（冻结字面量）。
pub const SCREEN_RECORDING_SETTINGS_URL: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture";

#[cfg(target_os = "macos")]
mod imp {
    use super::SCREEN_RECORDING_SETTINGS_URL;
    use std::ffi::c_void;
    use std::process::Command;

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGPreflightScreenCaptureAccess() -> u8;
        fn CGRequestScreenCaptureAccess() -> u8;
    }

    pub fn granted() -> bool {
        unsafe { CGPreflightScreenCaptureAccess() != 0 }
    }

    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        fn AXIsProcessTrusted() -> u8;
        fn AXIsProcessTrustedWithOptions(options: *const c_void) -> u8;
        /// CFStringRef：辅助功能提示开关的键（`kAXTrustedCheckOptionPrompt`）。
        static kAXTrustedCheckOptionPrompt: *const c_void;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        /// CFBooleanRef 单例，作为选项字典的值。
        static kCFBooleanTrue: *const c_void;
        static kCFTypeDictionaryKeyCallBacks: u8;
        static kCFTypeDictionaryValueCallBacks: u8;
        fn CFDictionaryCreate(
            allocator: *const c_void,
            keys: *const *const c_void,
            values: *const *const c_void,
            num_values: isize,
            key_callbacks: *const c_void,
            value_callbacks: *const c_void,
        ) -> *const c_void;
        fn CFRelease(cf: *const c_void);
    }

    pub fn accessibility_granted() -> bool {
        unsafe { AXIsProcessTrusted() != 0 }
    }

    /// Apple 推荐流程：`AXIsProcessTrustedWithOptions` 带上
    /// `kAXTrustedCheckOptionPrompt = true`，系统弹提示并把本应用登记进辅助功能列表。
    /// 返回调用时的信任状态（用户尚未在系统设置中打开开关时仍为 false）。
    pub fn request_accessibility() -> bool {
        unsafe {
            let key = kAXTrustedCheckOptionPrompt;
            let value = kCFBooleanTrue;
            let keys = [key];
            let values = [value];
            let options = CFDictionaryCreate(
                std::ptr::null(),
                keys.as_ptr(),
                values.as_ptr(),
                1,
                std::ptr::addr_of!(kCFTypeDictionaryKeyCallBacks).cast(),
                std::ptr::addr_of!(kCFTypeDictionaryValueCallBacks).cast(),
            );
            if options.is_null() {
                return false;
            }
            let trusted = AXIsProcessTrustedWithOptions(options) != 0;
            CFRelease(options);
            trusted
        }
    }

    pub fn request() -> bool {
        unsafe { CGRequestScreenCaptureAccess() != 0 }
    }

    pub fn open_settings() -> bool {
        Command::new("/usr/bin/open")
            .arg(SCREEN_RECORDING_SETTINGS_URL)
            .status()
            .map(|status| status.success())
            .unwrap_or(false)
    }

    pub fn open_accessibility_settings() -> bool {
        crate::permission::open_settings("accessibility")
    }
}

/// 非 macOS：没有屏幕录制授权概念，按已授权处理，避免上层误判为拒绝。
#[cfg(not(target_os = "macos"))]
mod imp {
    pub fn granted() -> bool {
        true
    }

    pub fn request() -> bool {
        true
    }

    pub fn open_settings() -> bool {
        false
    }

    pub fn accessibility_granted() -> bool {
        false
    }

    pub fn request_accessibility() -> bool {
        false
    }

    pub fn open_accessibility_settings() -> bool {
        false
    }
}

/// 只读探测：是否已授予屏幕录制权限（不弹窗、不打扰）。
pub fn screen_recording_granted() -> bool {
    imp::granted()
}

/// 显式申请：只应在用户点击「授权」时调用。
pub fn request_screen_recording() -> bool {
    imp::request()
}

/// 打开系统设置「隐私与安全性 → 屏幕录制」。
pub fn open_screen_recording_settings() -> bool {
    imp::open_settings()
}

/// 只读探测：是否已授予辅助功能权限（AX 控件探测用；不弹窗）。
pub fn accessibility_granted() -> bool {
    imp::accessibility_granted()
}

/// 显式申请辅助功能权限：只在用户点击「授权」时调用。
/// macOS 上通过 `AXIsProcessTrustedWithOptions` 弹系统提示并登记本应用；其它平台不适用。
pub fn request_accessibility() -> bool {
    imp::request_accessibility()
}

/// 打开系统设置「隐私与安全性 → 辅助功能」。
pub fn open_accessibility_settings() -> bool {
    imp::open_accessibility_settings()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_deep_link_is_frozen_literal() {
        assert_eq!(
            SCREEN_RECORDING_SETTINGS_URL,
            "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture"
        );
    }

    #[test]
    fn preflight_is_side_effect_free() {
        // 同一进程内结果稳定，且不 panic（不触发授权弹窗）。
        let first = screen_recording_granted();
        assert_eq!(first, screen_recording_granted());
    }
}
