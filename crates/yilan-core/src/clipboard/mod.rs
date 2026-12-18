//! 剪贴板领域层：模型、哈希、搜索、分类、容量与轮询口径。
//!
//! 只放纯函数与数据模型；DB、平台读写、图片编解码一律在 store / platform / desktop 层。

pub mod capacity;
pub mod classify;
pub mod export;
pub mod filter;
pub mod hash;
pub mod images;
pub mod limits;
pub mod model;
pub mod ocr;
pub mod organize;
pub mod poll;
pub mod rich;
pub mod search;
pub mod sort;
pub mod source;
pub mod template;

pub use capacity::{capacity_prune_ids, count_prune_ids, CapacityEntry};
pub use classify::{
    classify_extension, classify_path, summarize_files, text_kind, truncate_paths, FileCategory,
};
pub use export::{
    backup_name, bundle_name, image_file_is_safe, stamp, unique_bundle_name, unique_by_hash,
    validate, ExportItem, ExportManifest, BUNDLE_PREFIX, IMAGES_DIR, MANIFEST_FILE, SCHEMA_VERSION,
};
pub use filter::{matches_ignored, pattern_is_valid};
pub use hash::{normalize_newlines, normalize_text, preview_text, sha256_hex, truncate_utf8};
pub use images::save_image_copy;
pub use limits::*;
pub use model::{
    CaptureMode, ClipChangedEvent, ClipCollection, ClipDraft, ClipEditResult, ClipExportResult,
    ClipFilter, ClipHighlight, ClipImportPreview, ClipImportResult, ClipItem, ClipKind,
    ClipPasteResult, ClipRow, ClipSearchResult, ClipSettings, ClipSnippet, ClipSnippetInput,
    ClipSource, ClipStack, ClipStatus, ClipTag, ClipboardAccess, Hotkey, OcrState, PasteOutcome,
    TextKind,
};
pub use ocr::{normalize_ocr_text, retry_allowed, should_enqueue, MAX_OCR_ATTEMPTS, OCR_MAX_CHARS};
pub use organize::{
    move_id, normalize_collection_name, normalize_tag, normalize_tags, COLLECTION_NAME_MAX_CHARS,
    MAX_TAGS_PER_ITEM, TAG_MAX_CHARS,
};
pub use poll::{capture_tick_ms, poll_interval_ms, should_poll_capture, ON_DEMAND_TICK_MS};
pub use rich::{accept_rich, capture_rich, capture_rich_with_limit, is_rich, RichCapture};
pub use search::{
    best_score, escape_like, highlight_ranges, like_pattern, rank_rows, score,
    search as search_rows, SearchError, SearchMode,
};
pub use sort::ClipSortMode;
pub use source::{SourceFilter, UNKNOWN_SOURCE};
pub use template::{render_now, render_template, TemplateContext};
