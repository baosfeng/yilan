//! Token 用量扫描层：发现会话文件、zstd 多帧解码、逐行解析、增量判定。
//!
//! 口径全部来自 `yilan_core::token`；本 crate 只做 IO 与并行。

pub mod discover;
pub mod plan;
pub mod scan;

pub use discover::{
    discover, discover_all, discover_claude, discover_codex, discover_copilot, discover_gemini,
    discover_openclaw, discover_opencode, DiscoverError, SessionFile, SourceRoots,
};
pub use plan::{plan_changes, ScanMark};
pub use scan::{
    scan_chunk, scan_file, scan_reader, scan_source_file, scan_sources_chunk, FileScan, ScanError,
};
