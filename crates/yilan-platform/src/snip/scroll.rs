//! 滚动注入：向系统投递带 phase 序列的滚轮事件（滚动截图的分段驱动）。
//!
//! 真机口径（M6 起累积的历史结论，别再重复踩）：合成滚轮三件缺一不可 ——
//! ① `CGEvent.location` 指到目标窗口上；② phase 序列 began / changed / ended；
//! ③ 走全局 `.cghidEventTap` 投递。缺任何一件，目标 App 不滚。
//!
//! 方向：`points > 0` = 想看更靠后的内容（页面往下滚），内部换算成负的 CG 滚动增量；
//! 系统「自然滚动」反向时由调用方传 `inverted = true`（抓取端可自动试一次方向）。

use yilan_core::snip::geometry::Point;

/// 单次滚动像素上限：防误传超大值让页面跳飞。
pub const MAX_SCROLL_POINTS: f64 = 20_000.0;
/// 相邻相位之间的间隔（毫秒）：0 间隔部分 App 会把三个事件合并成一个。
pub const PHASE_GAP_MS: u64 = 12;

/// 滚动注入失败原因。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScrollError {
    /// 当前平台没有滚动注入实现。
    Unsupported,
    /// 事件创建 / 投递失败。
    Failed(String),
}

impl ScrollError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Unsupported => "unsupported",
            Self::Failed(_) => "failed",
        }
    }

    pub fn message(&self) -> String {
        match self {
            Self::Unsupported => "当前平台暂不支持滚动截图".to_string(),
            Self::Failed(reason) => format!("滚动注入失败：{reason}"),
        }
    }
}

/// 一次滚动的三个相位增量（began / changed / ended）：只有中间那个带实际像素。
///
/// 纯函数，便于单测方向与夹边；真正投递在 [`imp`] 里。
pub fn wheel_steps(points: f64, inverted: bool) -> [i64; 3] {
    let magnitude = if points.is_finite() {
        points.abs().round().clamp(1.0, MAX_SCROLL_POINTS)
    } else {
        1.0
    } as i64;
    // CG 口径：正值 = 内容往回滚（看到更早的内容），所以「往下看」要取负。
    // NaN 按正方向（往下看）处理，与夹边后的 1 一致。
    let mut value = if points.is_nan() || points >= 0.0 {
        -magnitude
    } else {
        magnitude
    };
    if inverted {
        value = -value;
    }
    [0, value, 0]
}

#[cfg(target_os = "macos")]
mod imp {
    use std::ffi::c_void;
    use std::thread::sleep;
    use std::time::Duration;

    use yilan_core::snip::geometry::Point;

    use super::{wheel_steps, ScrollError, PHASE_GAP_MS};

    /// kCGScrollEventUnitPixel
    const UNITS_PIXEL: u32 = 0;
    /// kCGHIDEventTap
    const HID_EVENT_TAP: u32 = 0;
    /// kCGScrollWheelEventIsContinuous
    const FIELD_IS_CONTINUOUS: u32 = 88;
    /// kCGScrollWheelEventScrollPhase
    const FIELD_SCROLL_PHASE: u32 = 99;
    /// kCGScrollPhaseBegan / Changed / Ended
    const PHASE_BEGAN: i64 = 1;
    const PHASE_CHANGED: i64 = 2;
    const PHASE_ENDED: i64 = 4;

    /// CGPoint：左上原点、全局显示坐标（与抓屏口径一致）。
    #[repr(C)]
    struct CGPoint {
        x: f64,
        y: f64,
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGEventCreateScrollWheelEvent2(
            source: *const c_void,
            units: u32,
            wheel_count: u32,
            wheel1: i32,
            wheel2: i32,
            wheel3: i32,
        ) -> *const c_void;
        fn CGEventSetLocation(event: *const c_void, location: CGPoint);
        fn CGEventSetIntegerValueField(event: *const c_void, field: u32, value: i64);
        fn CGEventPost(tap: u32, event: *const c_void);
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFRelease(value: *const c_void);
    }

    pub fn scroll(point: Point, points: f64, inverted: bool) -> Result<(), ScrollError> {
        let steps = wheel_steps(points, inverted);
        for (phase, wheel) in [
            (PHASE_BEGAN, steps[0]),
            (PHASE_CHANGED, steps[1]),
            (PHASE_ENDED, steps[2]),
        ] {
            // SAFETY: 纯 C API，事件对象由 CFRelease 归还；参数都是立即值。
            unsafe {
                let event = CGEventCreateScrollWheelEvent2(
                    std::ptr::null(),
                    UNITS_PIXEL,
                    1,
                    wheel as i32,
                    0,
                    0,
                );
                if event.is_null() {
                    return Err(ScrollError::Failed("创建滚轮事件失败".to_string()));
                }
                CGEventSetLocation(
                    event,
                    CGPoint {
                        x: point.x,
                        y: point.y,
                    },
                );
                CGEventSetIntegerValueField(event, FIELD_SCROLL_PHASE, phase);
                CGEventSetIntegerValueField(event, FIELD_IS_CONTINUOUS, 1);
                CGEventPost(HID_EVENT_TAP, event);
                CFRelease(event);
            }
            sleep(Duration::from_millis(PHASE_GAP_MS));
        }
        Ok(())
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    use yilan_core::snip::geometry::Point;

    use super::ScrollError;

    pub fn scroll(_point: Point, _points: f64, _inverted: bool) -> Result<(), ScrollError> {
        Err(ScrollError::Unsupported)
    }
}

/// 在 `point`（全局 CG 点，左上原点）处滚动 `points` 像素。
pub fn scroll_at(point: Point, points: f64) -> Result<(), ScrollError> {
    imp::scroll(point, points, false)
}

/// 同上，但可翻转方向（系统「自然滚动」开着时用）。
pub fn scroll_at_inverted(point: Point, points: f64, inverted: bool) -> Result<(), ScrollError> {
    imp::scroll(point, points, inverted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wheel_steps_put_pixels_on_the_changed_phase_only() {
        assert_eq!(wheel_steps(600.0, false), [0, -600, 0]);
        assert_eq!(wheel_steps(-600.0, false), [0, 600, 0]);
        // 自然滚动反向。
        assert_eq!(wheel_steps(600.0, true), [0, 600, 0]);
    }

    #[test]
    fn wheel_steps_clamp_and_survive_bad_values() {
        assert_eq!(wheel_steps(0.0, false), [0, -1, 0]);
        assert_eq!(wheel_steps(f64::NAN, false), [0, -1, 0]);
        assert_eq!(wheel_steps(1e9, false)[1], -(MAX_SCROLL_POINTS as i64));
    }

    #[test]
    fn scroll_errors_have_stable_codes() {
        assert_eq!(ScrollError::Unsupported.code(), "unsupported");
        assert_eq!(ScrollError::Failed("x".to_string()).code(), "failed");
        assert!(ScrollError::Unsupported.message().contains("滚动截图"));
    }
}
