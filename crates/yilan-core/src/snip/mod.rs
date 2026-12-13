//! 截图与贴图纯逻辑层：几何、标注、撤销栈、选区状态机、键位、命名与剪贴板预算。
//!
//! 红线（契约 §8）：不出现 objc2 / tauri / cfg(target_os)，坐标一律 f64（点或像素）。

pub mod annotation;
pub mod budget;
pub mod format;
pub mod geometry;
pub mod key_command;
pub mod naming;
pub mod pin;
pub mod pin_image;
pub mod pin_keys;
pub mod render;
pub mod selection;
pub mod stack;
pub mod window_hit;

pub use annotation::{
    next_number, next_z, Annotation, AnnotationKind, EffectStyle, Rgba, Style, TextStyle,
};
pub use budget::{
    decide, decide_from_sizes, BudgetTier, PasteboardChoice, PASTEBOARD_BUDGET_BYTES,
};
pub use format::{clamp_jpeg_quality, SnipFormat};
pub use geometry::{
    appkit_to_cg_y, assign_single, cg_to_appkit_y, compose_point, overlap_area, pixel_to_point,
    point_to_pixel, primary_display, to_pixel, AssignError, Assignment, DisplayGeometry, Edge,
    PixelRect, Point, Rect, Size,
};
pub use key_command::{resolve, resolve_char, Key, KeyCommand, KeyInput, Modifiers};
pub use naming::{file_name, timestamp, unique_file_name, unique_file_name_with};
pub use pin::{ClosedPin, PinRegistry, PinState};
pub use pin_image::{zoom_around, PinTransform, RgbaBuffer, PIN_KEY_ZOOM_STEP};
pub use pin_keys::PinCommand;
pub use render::{arrow_head, plan, plan_one, ComposeView, DrawCmd};
pub use selection::{hit_handle, Handle, SelectionPhase, SelectionState};
pub use stack::{AnnotationStack, MAX_HISTORY};
pub use window_hit::{
    accepts, dock_band, hit_test, layer_allowed, selection_for_point, WindowCandidate,
};
