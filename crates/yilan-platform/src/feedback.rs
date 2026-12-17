//! 触觉反馈（macOS `NSHapticFeedbackManager`）。
//!
//! 通过 objc2 运行时消息动态调用，不依赖额外 crate feature；非 macOS 明确返回 false（不可用）。
//! 触觉是增强通道：调用失败不影响通知/音效，由调用方只记日志。

/// 触发一次标准触觉反馈；返回是否成功派发。
pub fn haptic_standard() -> bool {
    #[cfg(target_os = "macos")]
    {
        // NSHapticFeedbackManager 在 AppKit；pattern Generic = 0，performanceTime Default = 0。
        use objc2::msg_send;
        use objc2::runtime::{AnyClass, AnyObject};
        unsafe {
            let Some(class) = AnyClass::get(c"NSHapticFeedbackManager") else {
                return false;
            };
            let performer: *mut AnyObject = msg_send![class, defaultPerformer];
            if performer.is_null() {
                return false;
            }
            let _: () =
                msg_send![performer, performFeedbackPattern: 0isize, performanceTime: 0isize];
        }
        true
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}
