//! Token 用量领域模型与 JSON 契约（全部 snake_case）。

use serde::{Deserialize, Serialize};

use crate::clipboard::hash::sha256_hex;
use crate::token::blocks::TokenBlockReport;
use crate::token::cost::TokenCostTotals;
use crate::token::source::TokenSourceRow;

/// provider 缺失时的落值。
pub const UNKNOWN_PROVIDER: &str = "unknown";
/// model 缺失时的落值（UI 显示「—」）。
pub const FALLBACK_MODEL: &str = "—";

/// 四桶互斥用量：未缓存输入 / 输出 / 缓存读 / 缓存写。
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TokenUsage {
    pub uncached_in: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
}

impl TokenUsage {
    pub fn total(&self) -> u64 {
        self.uncached_in
            .saturating_add(self.output)
            .saturating_add(self.cache_read)
            .saturating_add(self.cache_write)
    }

    pub fn add(&mut self, other: &TokenUsage) {
        self.uncached_in = self.uncached_in.saturating_add(other.uncached_in);
        self.output = self.output.saturating_add(other.output);
        self.cache_read = self.cache_read.saturating_add(other.cache_read);
        self.cache_write = self.cache_write.saturating_add(other.cache_write);
    }
}

/// 一条已解析、已带时间的用量事件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TokenEvent {
    pub session_id: String,
    pub cwd: String,
    pub provider: String,
    pub model: String,
    pub ts_ms: i64,
    pub usage: TokenUsage,
}

/// 内容键：sha256(session_id ⇥ ts_ms ⇥ provider ⇥ model ⇥ 四桶)，唯一索引冲突即跳过。
pub fn content_key(event: &TokenEvent) -> String {
    let raw = format!(
        "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
        event.session_id,
        event.ts_ms,
        event.provider,
        event.model,
        event.usage.uncached_in,
        event.usage.output,
        event.usage.cache_read,
        event.usage.cache_write
    );
    sha256_hex(raw.as_bytes())
}

/// 聚合用量与请求数。
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TokenTotals {
    pub usage: TokenUsage,
    pub requests: u64,
}

impl TokenTotals {
    pub fn add_event(&mut self, event: &TokenEvent) {
        self.usage.add(&event.usage);
        self.requests = self.requests.saturating_add(1);
    }

    pub fn add(&mut self, other: &TokenTotals) {
        self.usage.add(&other.usage);
        self.requests = self.requests.saturating_add(other.requests);
    }

    /// 缓存命中率 = cache_read / (cache_read + uncached_in)；分母 0 返回 None。
    pub fn cache_hit_rate(&self) -> Option<f64> {
        let denom = self.usage.cache_read.saturating_add(self.usage.uncached_in);
        (denom > 0).then_some(self.usage.cache_read as f64 / denom as f64)
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TokenRange {
    #[default]
    Today,
    Days7,
    Days30,
}

impl TokenRange {
    pub fn parse(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "7d" | "days7" | "week" | "7" => Self::Days7,
            "30d" | "days30" | "month" | "30" => Self::Days30,
            _ => Self::Today,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Today => "today",
            Self::Days7 => "days7",
            Self::Days30 => "days30",
        }
    }

    /// 窗口跨度（天）：今日 1、近 7 天 7、近 30 天 30。
    pub fn days(self) -> i64 {
        match self {
            Self::Today => 1,
            Self::Days7 => 7,
            Self::Days30 => 30,
        }
    }

    pub fn bucket_count(self) -> usize {
        match self {
            Self::Today => 24,
            _ => self.days() as usize,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TokenDimension {
    #[default]
    Project,
    Model,
    Session,
}

impl TokenDimension {
    pub fn parse(value: Option<&str>) -> Self {
        match value
            .unwrap_or("project")
            .trim()
            .to_ascii_lowercase()
            .as_str()
        {
            "model" => Self::Model,
            "session" | "sessions" => Self::Session,
            _ => Self::Project,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Project => "project",
            Self::Model => "model",
            Self::Session => "session",
        }
    }
}

/// 索引状态：事件 `yilan://token-updated` 的 payload。
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct TokenStatus {
    pub available: bool,
    pub error: Option<String>,
    pub indexing: bool,
    pub indexed_files: u32,
    pub total_files: u32,
    pub event_count: u64,
    pub last_scan_ms: Option<i64>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct TokenBucket {
    pub label: String,
    pub start_ms: i64,
    pub usage: Option<TokenUsage>,
    pub requests: u64,
    pub previous: Option<TokenUsage>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct TokenDistroRow {
    pub key: String,
    pub label: String,
    pub color_index: u8,
    pub usage: TokenUsage,
    pub requests: u64,
    pub sessions: u64,
    /// usage.total / 窗口内该维度全部合计（不是 TopN 求和）。
    pub share: f64,
    /// 该行已定价事件的金额；全部未定价 → `None`（不按 0 报）。
    pub cost: Option<f64>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TokenDistroSummary {
    pub usage: TokenUsage,
    pub requests: u64,
    pub sessions: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct TokenSparklines {
    pub uncached_in: Vec<u64>,
    pub output: Vec<u64>,
    pub cache_read: Vec<u64>,
    pub requests: Vec<u64>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct TokenSnapshot {
    pub range: String,
    pub dimension: String,
    pub generated_ms: i64,
    /// 来源筛选：`all` 或 `dsh` / `claude-code` / `codex` / `opencode`。
    pub source: String,
    /// 窗口内各来源汇总（始终覆盖全量事件，不受 `source` 筛选影响）。
    pub sources: Vec<TokenSourceRow>,
    pub totals: TokenTotals,
    pub previous: TokenTotals,
    pub cache_hit_rate: Option<f64>,
    pub cache_hit_rate_previous: Option<f64>,
    pub series: Vec<TokenBucket>,
    pub previous_series: Vec<TokenBucket>,
    pub distro: Vec<TokenDistroRow>,
    pub summary: TokenDistroSummary,
    pub sparklines: TokenSparklines,
    /// 窗口成本（USD 或定价表声明的币种）；窗口无事件 → `None`。
    pub cost: Option<TokenCostTotals>,
    pub cost_previous: Option<TokenCostTotals>,
    pub cost_currency: String,
    /// 窗口内没有定价的模型名（UI 单列提示，金额不计入 `cost`）。
    pub unpriced_models: Vec<String>,
    /// 当前 5 小时滚动窗口（含 burn rate 与预测）。
    pub blocks: TokenBlockReport,
}

/// 二级页载荷：`kind` 区分四种形状（与前端 TS 联合类型逐字对齐）。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(untagged)]
pub enum TokenDetail {
    Cache(TokenCacheDetail),
    Bucket(TokenBucketDetail),
    Hourly(TokenHourlyDetail),
    Trend(TokenTrendDetail),
}

/// 缓存命中页：环 + 四行拆分 + 14 点走势 + 对照 + 样本。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct TokenCacheDetail {
    pub kind: String,
    pub range: String,
    pub hit_rate: Option<f64>,
    pub previous_hit_rate: Option<f64>,
    pub usage: TokenUsage,
    /// 每桶命中率；无数据桶为 null，走势图据此断开。
    pub series: Vec<Option<f64>>,
    pub labels: Vec<String>,
    pub valid_buckets: u64,
    pub total_buckets: u64,
    pub compare_label: String,
    pub compare_note: String,
    pub saved_ratio: Option<f64>,
}

/// 单桶明细：小时桶或天桶。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct TokenBucketDetail {
    pub kind: String,
    pub range: String,
    pub bucket_label: String,
    pub start_ms: i64,
    pub usage: Option<TokenUsage>,
    pub requests: u64,
    pub previous: Option<TokenUsage>,
    pub previous_label: String,
    pub top_models: Vec<TokenModelRow>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct TokenModelRow {
    pub label: String,
    pub usage: TokenUsage,
    pub share: f64,
}

/// 今日 24 小时三段拆分。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct TokenHourlyDetail {
    pub kind: String,
    pub range: String,
    pub hours: Vec<TokenHourRow>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct TokenHourRow {
    pub label: String,
    pub cache_read: Option<u64>,
    pub uncached_in: Option<u64>,
    pub output: Option<u64>,
}

/// 天趋势明细（上限 33 天）。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct TokenTrendDetail {
    pub kind: String,
    pub range: String,
    pub days: Vec<TokenTrendDay>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct TokenTrendDay {
    pub label: String,
    pub date: String,
    pub usage: Option<TokenUsage>,
    pub requests: u64,
    pub hit_rate: Option<f64>,
}
