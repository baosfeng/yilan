//! 截图平台能力：屏幕列表、抓屏、窗口列表、屏幕录制权限。
//!
//! 坐标口径：全局 CG 坐标，左上原点、单位点，多屏可为负。
//! 像素尺寸取 `CGDisplayCopyDisplayMode().pixelWidth`，**不用** `CGDisplayPixelsWide`
//! （macOS 27 的 2x 屏上它返回点数，见 `docs/14-M6契约.md` §1.3）。

pub mod ax;
pub mod capture;
pub mod compose;
pub mod display;
pub mod geometry;
pub mod opener;
pub mod permission;
pub mod pin_render;
pub mod scroll;
pub mod window_filter;
pub mod window_list;

pub use ax::{control_at_point, ControlInfo};
pub use capture::{capture_region, CaptureError, CapturedImage};
pub use compose::{base64_encode, compose, compose_rgba, Bitmap, ComposeError};
pub use display::{list_displays, primary_display_height, DisplayInfo};
pub use geometry::SnipRect;
pub use scroll::{scroll_at, scroll_at_inverted, wheel_steps, ScrollError};
pub use window_filter::{hit_test, WindowSelection};
pub use window_list::{list_windows, WindowInfo};
