//! 剪贴板领域层：模型、哈希、搜索、分类、容量与轮询口径。
//!
//! 只放纯函数与数据模型；DB、平台读写、图片编解码一律在 store / platform / desktop 层。

pub mod capacity;
pub mod classify;
pub mod export;
pub mod hash;
pub mod limits;
pub mod model;
pub mod poll;
pub mod rich;
pub mod search;
pub mod source;

pub use capacity::{capacity_prune_ids, count_prune_ids, CapacityEntry};
pub use classify::{
    classify_extension, classify_path, summarize_files, text_kind, truncate_paths, FileCategory,
};
pub use export::{
    backup_name, bundle_name, image_file_is_safe, stamp, unique_bundle_name, unique_by_hash,
    validate, ExportItem, ExportManifest, BUNDLE_PREFIX, IMAGES_DIR, MANIFEST_FILE, SCHEMA_VERSION,
};
pub use hash::{normalize_newlines, normalize_text, preview_text, sha256_hex, truncate_utf8};
pub use limits::*;
pub use model::{
    CaptureMode, ClipChangedEvent, ClipDraft, ClipExportResult, ClipFilter, ClipImportPreview,
    ClipImportResult, ClipItem, ClipKind, ClipPasteResult, ClipRow, ClipSearchResult, ClipSettings,
    ClipSource, ClipStack, ClipStatus, ClipboardAccess, Hotkey, PasteOutcome, TextKind,
};
pub use poll::poll_interval_ms;
pub use rich::{accept_rich, capture_rich, capture_rich_with_limit, is_rich, RichCapture};
pub use search::{
    best_score, escape_like, like_pattern, rank_rows, score, search as search_rows, SearchError,
    SearchMode,
};
pub use source::{SourceFilter, UNKNOWN_SOURCE};
