//! 截图与贴图纯逻辑层：几何、标注、撤销栈、选区状态机、键位、命名与剪贴板预算。
//!
//! 红线（契约 §8）：不出现 objc2 / tauri / cfg(target_os)，坐标一律 f64（点或像素）。

pub mod after_capture;
pub mod annotation;
pub mod beautify;
pub mod budget;
pub mod combine;
pub mod format;
pub mod geometry;
pub mod history;
pub mod hotkey;
pub mod hotkey_conflict;
pub mod key_command;
pub mod magnifier;
pub mod naming;
pub mod pin;
pub mod pin_content;
pub mod pin_image;
pub mod pin_keys;
pub mod pin_store;
pub mod render;
pub mod scroll;
pub mod selection;
pub mod stack;
pub mod transform;
pub mod upload;
pub mod window_hit;

pub use annotation::{
    next_number, next_z, Annotation, AnnotationKind, ArrowStyle, EffectStyle, Rgba, Style,
    TextStyle, WatermarkAnchor,
};
pub use beautify::{OutputPreset, OutputStyle};
pub use budget::{
    decide, decide_from_sizes, BudgetTier, PasteboardChoice, PASTEBOARD_BUDGET_BYTES,
};
pub use combine::{CombineLayout, CombineOptions, CombinePlan, Placement};
pub use format::{clamp_jpeg_quality, SnipFormat};
pub use geometry::{
    appkit_to_cg_y, assign_single, cg_to_appkit_y, compose_point, overlap_area, pixel_to_point,
    point_to_pixel, primary_display, to_pixel, AssignError, Assignment, DisplayGeometry, Edge,
    PixelRect, Point, Rect, Size,
};
pub use history::{AnnotationSidecar, HistoryFile, RectJson, SnipHistoryEntry};
pub use hotkey::{Chord, Issue, Modifier, Plan, SnipAction};
pub use hotkey_conflict::{
    configured_hotkeys, conflict_matrix, conflicts_for, in_app_conflict_reason, reserved_reason,
    ConflictKind, HotkeyConflict, HotkeyGroup, HotkeyPeer, NamedHotkey, RESERVED_KEYS,
};
pub use key_command::{resolve, resolve_char, Key, KeyCommand, KeyInput, Modifiers};
pub use magnifier::{
    format_hex, format_rgb, pixel_index, plan as magnifier_plan, sample_at_point, sample_rgba,
    MagnifierPlan, MAGNIFIER_GAP, MAGNIFIER_MARGIN, MAGNIFIER_READOUT_HEIGHT, MAGNIFIER_SIZE,
    MAGNIFIER_SPAN, MAGNIFIER_ZOOM,
};
pub use naming::{file_name, timestamp, unique_file_name, unique_file_name_with};
pub use pin::{ClosedPin, PinRegistry, PinState};
pub use pin_content::{
    color_swatch, file_pin_shows_original, is_image_file_path, normalize_hex_color,
    normalize_pin_text, parse_hex_color, PinContent, PIN_COLOR_SWATCH_PX, PIN_TEXT_MAX_CHARS,
};
pub use pin_image::{zoom_around, PinTransform, RgbaBuffer, PIN_KEY_ZOOM_STEP};
pub use pin_keys::PinCommand;
pub use pin_store::{PinManifest, PinRecord, PIN_MANIFEST_FILE, PIN_MANIFEST_VERSION};
pub use render::{
    arrow_head, plan, plan_one, spotlight_alpha, watermark_origin, ComposeView, DrawCmd,
    SPOTLIGHT_DIM_ALPHA, WATERMARK_MARGIN,
};
pub use scroll::{
    find_overlap, find_overlap_min, row_hash, Frame, Overlap, StitchOutcome, Stitcher, MAX_HEIGHT,
    MAX_SEGMENTS, MIN_MATCH_ROWS, MIN_OVERLAP_ROWS,
};
pub use selection::{hit_handle, Handle, SelectionPhase, SelectionState};
pub use stack::{AnnotationStack, MAX_HISTORY};
pub use transform::{normalize_rotate, TransformPlan};
pub use window_hit::{
    accepts, add_region, clamp_regions, clip_control, clip_to_display, cycle, display_candidates,
    dock_band, hit_target, hit_test, layer_allowed, normalize_region, pick_local, remove_region_at,
    same_region, selection_for_point, to_local, toggle_layer, toggle_region, ControlCandidate,
    Target, TargetHit, WindowCandidate, WindowPick,
};
