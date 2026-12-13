//! 屏幕活动状态：锁屏 / 主显示器休眠时暂停额度拉取。
//!
//! 判据 = 「未锁屏 且 主显示器未休眠」（契约「暂停监听实现」）。
//! 桌面侧 1s tick 轮询本函数，比依赖 `NSWorkspace` / 分布式通知更不容易卡在暂停态
//! （老项目自己也承认通知会丢，另加了 30 秒自检兜底）。

/// 一次观测到的屏幕状态。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScreenActivity {
    pub locked: bool,
    pub display_asleep: bool,
}

impl ScreenActivity {
    /// 全亮、未锁屏。
    pub fn active() -> Self {
        Self::default()
    }

    /// 是否应当暂停（锁屏或显示器休眠任一成立）。
    pub fn paused(self) -> bool {
        self.locked || self.display_asleep
    }

    /// 纯函数去重：返回 `Some(next)` 仅当状态真的变了（事件推送用）。
    pub fn transition(self, next: Self) -> Option<Self> {
        (self != next).then_some(next)
    }
}

#[cfg(target_os = "macos")]
pub fn screen_activity() -> ScreenActivity {
    use crate::cf;

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGSessionCopyCurrentDictionary() -> cf::CFDictionaryRef;
        fn CGMainDisplayID() -> u32;
        fn CGDisplayIsAsleep(display: u32) -> i32;
    }

    // 会话字典键名由 CoreGraphics 私有头定义，值形态稳定（布尔 / 数字）。
    let session = unsafe { CGSessionCopyCurrentDictionary() };
    let locked = cf::dict_get(session, "CGSSessionScreenIsLocked")
        .and_then(cf::boolean)
        .unwrap_or(false);
    cf::release(session);

    let display_asleep = unsafe { CGDisplayIsAsleep(CGMainDisplayID()) } != 0;
    ScreenActivity {
        locked,
        display_asleep,
    }
}

/// 非 macOS：暂不探测（Windows / Linux 的会话锁检测各需一套 API），按「未暂停」降级。
#[cfg(not(target_os = "macos"))]
pub fn screen_activity() -> ScreenActivity {
    ScreenActivity::active()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_unlocked_and_awake_keeps_running() {
        assert!(!ScreenActivity::active().paused());
        assert!(ScreenActivity {
            locked: true,
            display_asleep: false
        }
        .paused());
        assert!(ScreenActivity {
            locked: false,
            display_asleep: true
        }
        .paused());
        assert!(ScreenActivity {
            locked: true,
            display_asleep: true
        }
        .paused());
    }

    #[test]
    fn transition_only_reports_real_changes() {
        let active = ScreenActivity::active();
        assert_eq!(active.transition(active), None);
        let sleeping = ScreenActivity {
            locked: false,
            display_asleep: true,
        };
        assert_eq!(active.transition(sleeping), Some(sleeping));
        assert_eq!(sleeping.transition(sleeping), None);
        assert_eq!(sleeping.transition(active), Some(active));
    }

    #[test]
    fn probing_does_not_panic() {
        let current = screen_activity();
        // 结果取决于当前屏幕状态，只断言可重复且不崩。
        assert_eq!(screen_activity(), current);
    }
}
