//! Token 用量领域层：模型、行解析、时间窗口、聚合与二级页口径。
//!
//! 只放纯函数与数据模型；文件扫描 / zstd 解码在 `yilan-token`，SQLite 在 `yilan-store`，
//! Tauri 命令与后台索引在 `yilan-desktop`。

pub mod aggregate;
pub mod blocks;
pub mod cost;
pub mod detail;
pub mod litellm;
pub mod model;
pub mod parse;
pub mod source;
pub mod sources;
pub mod sources_more;
pub mod windows;

pub use aggregate::{
    distro, previous_series, series, sessions_in, snapshot, snapshot_with, snapshot_with_source,
    source_rows, sparklines, totals_in,
};
pub use blocks::{
    block_end_ms, block_label, block_start_ms, TokenBlockHour, TokenBlockReport, TokenBlockTotals,
};
pub use cost::{CostAmounts, ModelPrice, PriceTable, TokenCostTotals};
pub use detail::{detail, DetailKind};
pub use model::{
    content_key, TokenBucket, TokenBucketDetail, TokenCacheDetail, TokenDetail, TokenDimension,
    TokenDistroRow, TokenDistroSummary, TokenEvent, TokenHourRow, TokenHourlyDetail, TokenModelRow,
    TokenRange, TokenSnapshot, TokenSparklines, TokenStatus, TokenTotals, TokenTrendDay,
    TokenTrendDetail, TokenUsage, FALLBACK_MODEL, UNKNOWN_PROVIDER,
};
pub use parse::{interesting, parse_line, ParsedLine};
pub use source::{
    provider_of, source_label, source_of, split_provider, TokenSource, TokenSourceRow,
};
pub use sources::{
    parse_iso8601_ms, parse_opencode_document, ClaudeCodeParser, CodexParser, SourceParseStats,
};
pub use sources_more::{parse_gemini_document, CopilotParser, GeminiParser, OpenClawParser};
pub use windows::{Window, TZ_OFFSET_MS};
