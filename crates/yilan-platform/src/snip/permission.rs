//! 屏幕录制权限（TCC）：preflight 与 request 分离，深链进系统设置。
//!
//! 启动路径只调 preflight；request 只挂在用户显式操作上（M6 契约 §1.2）。

/// 系统设置「屏幕录制」深链（冻结字面量）。
pub const SCREEN_RECORDING_SETTINGS_URL: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture";

#[cfg(target_os = "macos")]
mod imp {
    use super::SCREEN_RECORDING_SETTINGS_URL;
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
    }

    pub fn accessibility_granted() -> bool {
        unsafe { AXIsProcessTrusted() != 0 }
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
