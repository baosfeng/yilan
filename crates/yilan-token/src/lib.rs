//! Token 用量扫描层：发现会话文件、zstd 多帧解码、逐行解析、增量判定。
//!
//! 口径全部来自 `yilan_core::token`；本 crate 只做 IO 与并行。

pub mod discover;
pub mod plan;
pub mod scan;

pub use discover::{discover, DiscoverError, SessionFile};
pub use plan::{plan_changes, ScanMark};
pub use scan::{scan_chunk, scan_file, scan_reader, FileScan, ScanError};
