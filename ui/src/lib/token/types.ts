/// Token 命令契约（docs/10-M4契约.md「领域模型」节），字段一律 snake_case。
export type TokenRange = "today" | "days7" | "days30";
export type TokenDimension = "project" | "model";
export type TokenDetailKind = "cache" | "bucket" | "hourly" | "trend";

/// 四桶互斥：inputTokens = 未缓存输入（不含缓存命中），cacheWrite 当前恒 0。
export interface TokenUsage {
  uncached_in: number;
  output: number;
  cache_read: number;
  cache_write: number;
}

export interface TokenTotals {
  usage: TokenUsage;
  requests: number;
}

export interface TokenBucket {
  label: string;
  start_ms: number;
  /// null = 该桶无数据（不补 0）：柱留空列、折线断开。
  usage: TokenUsage | null;
  requests: number;
  previous: TokenUsage | null;
}

export interface TokenDistroRow {
  key: string;
  label: string;
  color_index: number;
  usage: TokenUsage;
  requests: number;
  sessions: number;
  /// usage.total / 窗口全部合计（不是 TopN 求和）。
  share: number;
}

export interface TokenDistroSummary {
  usage: TokenUsage;
  requests: number;
  sessions: number;
}

export interface TokenSparklines {
  uncached_in: number[];
  output: number[];
  cache_read: number[];
  requests: number[];
}

export interface TokenSnapshot {
  range: string;
  generated_ms: number;
  totals: TokenTotals;
  previous: TokenTotals;
  cache_hit_rate: number | null;
  cache_hit_rate_previous: number | null;
  series: TokenBucket[];
  previous_series: TokenBucket[];
  distro: TokenDistroRow[];
  summary: TokenDistroSummary;
  sparklines: TokenSparklines;
}

export interface TokenStatus {
  available: boolean;
  error: string | null;
  indexing: boolean;
  indexed_files: number;
  total_files: number;
  event_count: number;
  last_scan_ms: number | null;
}

/// 二级页：cache（缓存命中）/ bucket（单桶）/ hourly（按小时三段）/ trend（天趋势）。
export interface TokenCacheDetail {
  kind: "cache";
  range: string;
  /// 分母 0 时为 null → UI 显示「—」。
  hit_rate: number | null;
  previous_hit_rate: number | null;
  usage: TokenUsage;
  /// 每桶命中率；无数据桶为 null，走势图据此断开。
  series: (number | null)[];
  labels: string[];
  valid_buckets: number;
  total_buckets: number;
  compare_label: string;
  compare_note: string;
  saved_ratio: number | null;
}

export interface TokenModelRow {
  label: string;
  usage: TokenUsage;
  share: number;
}

export interface TokenBucketDetail {
  kind: "bucket";
  range: string;
  bucket_label: string;
  start_ms: number;
  usage: TokenUsage | null;
  requests: number;
  previous: TokenUsage | null;
  previous_label: string;
  top_models: TokenModelRow[];
}

export interface TokenHourRow {
  label: string;
  cache_read: number | null;
  uncached_in: number | null;
  output: number | null;
}

export interface TokenHourlyDetail {
  kind: "hourly";
  range: string;
  hours: TokenHourRow[];
}

export interface TokenTrendDay {
  label: string;
  date: string;
  usage: TokenUsage | null;
  requests: number;
  hit_rate: number | null;
}

export interface TokenTrendDetail {
  kind: "trend";
  range: string;
  days: TokenTrendDay[];
}

export type TokenDetail =
  | TokenCacheDetail
  | TokenBucketDetail
  | TokenHourlyDetail
  | TokenTrendDetail;

/// total = 四桶之和；cache_write 当前恒 0 但不写死，避免数据源变化后口径漂移。
export function usageTotal(usage: TokenUsage | null | undefined): number {
  if (!usage) return 0;
  return usage.uncached_in + usage.output + usage.cache_read + usage.cache_write;
}

export function emptyUsage(): TokenUsage {
  return { uncached_in: 0, output: 0, cache_read: 0, cache_write: 0 };
}

export function addUsage(a: TokenUsage, b: TokenUsage): TokenUsage {
  return {
    uncached_in: a.uncached_in + b.uncached_in,
    output: a.output + b.output,
    cache_read: a.cache_read + b.cache_read,
    cache_write: a.cache_write + b.cache_write,
  };
}

/// 命中率 = cache_read / (cache_read + uncached_in)；分母 0 → null（显示「—」）。
export function hitRate(usage: TokenUsage | null | undefined): number | null {
  if (!usage) return null;
  const denom = usage.cache_read + usage.uncached_in;
  return denom > 0 ? usage.cache_read / denom : null;
}

export const RANGE_LABEL: Record<TokenRange, string> = {
  today: "今日",
  days7: "近 7 天",
  days30: "近 30 天",
};

export const DIMENSION_LABEL: Record<TokenDimension, string> = {
  project: "项目",
  model: "模型",
};
