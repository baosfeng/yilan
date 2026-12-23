/// Token 命令契约（docs/10-M4契约.md「领域模型」节），字段一律 snake_case。
export type TokenRange = "today" | "days7" | "days30";
export type TokenDimension = "project" | "model" | "session";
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
  /// 该行已定价事件的金额；全部未定价 → null（不按 0 报）。
  cost: number | null;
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

/// 窗口成本合计：`unpriced_events > 0` 时金额只覆盖已定价事件。
export interface TokenCostTotals {
  input: number;
  output: number;
  cache_read: number;
  cache_write: number;
  total: number;
  /// 缓存节省金额 = 缓存读 token × (未缓存价 − 缓存读价)。
  cache_saved: number;
  priced_events: number;
  unpriced_events: number;
}

/// 5 小时块内的单个小时格。
export interface TokenBlockHour {
  label: string;
  start_ms: number;
  usage: TokenUsage | null;
  cost: number | null;
}

export interface TokenBlockTotals {
  usage: TokenUsage;
  requests: number;
  sessions: number;
  cost: number | null;
}

/// 当前 5 小时滚动窗口（整点对齐、每块 5h）。
export interface TokenBlockReport {
  start_ms: number;
  end_ms: number;
  label: string;
  elapsed_ms: number;
  remaining_ms: number;
  totals: TokenBlockTotals;
  previous: TokenBlockTotals | null;
  hours: TokenBlockHour[];
  burn_window_ms: number;
  burn_tokens_per_min: number | null;
  burn_cost_per_hour: number | null;
  projected_tokens: number | null;
  projected_cost: number | null;
  unpriced_events: number;
}

/// 数据源汇总行（快照窗口内的合计；始终覆盖全量事件，不受当前来源筛选影响）。
export interface TokenSourceRow {
  source: string;
  label: string;
  totals: TokenTotals;
  sessions: number;
  /// 该来源已定价事件金额；全部未定价 → null。
  cost: number | null;
  unpriced_requests: number;
}

export interface TokenSnapshot {
  range: string;
  generated_ms: number;
  /// 当前来源筛选："all" 或来源 id（dsh / claude-code / codex / opencode / gemini / copilot / openclaw）。
  source?: string;
  /// 窗口内各来源汇总（切换条的数据源）。
  sources?: TokenSourceRow[];
  totals: TokenTotals;
  previous: TokenTotals;
  cache_hit_rate: number | null;
  cache_hit_rate_previous: number | null;
  series: TokenBucket[];
  previous_series: TokenBucket[];
  distro: TokenDistroRow[];
  summary: TokenDistroSummary;
  sparklines: TokenSparklines;
  /// 窗口成本；窗口无事件 → null。
  cost: TokenCostTotals | null;
  cost_previous: TokenCostTotals | null;
  /// 定价表声明的币种（默认 USD）。
  cost_currency: string;
  /// 窗口内没有定价的模型名（金额不计入 cost）。
  unpriced_models: string[];
  /// 当前 5 小时滚动窗口。
  blocks: TokenBlockReport;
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

/// 成本可用值：没有事件 / 一条都没定价 → null（显示「—」，绝不显示 $0.00）。
export function costValue(totals: TokenCostTotals | null | undefined): number | null {
  if (!totals) return null;
  if (totals.priced_events === 0 && totals.unpriced_events > 0) return null;
  return totals.total;
}

export const RANGE_LABEL: Record<TokenRange, string> = {
  today: "今日",
  days7: "近 7 天",
  days30: "近 30 天",
};

export const DIMENSION_LABEL: Record<TokenDimension, string> = {
  project: "项目",
  model: "模型",
  session: "会话",
};
/// 来源 label 兜底（快照 sources 缺行时用）。
export const SOURCE_LABEL: Record<string, string> = {
  all: "全部",
  dsh: "DSH",
  "claude-code": "Claude Code",
  codex: "Codex",
  opencode: "OpenCode",
  gemini: "Gemini CLI",
  copilot: "GitHub Copilot CLI",
  openclaw: "OpenClaw",
};

export function sourceLabel(id: string): string {
  return SOURCE_LABEL[id] ?? id;
}

/// 页头 / 副标题的来源展示名：all → 「全部来源」，其余走 SOURCE_LABEL 兜底。
export function sourceDisplay(id: string): string {
  return id === "all" ? "全部来源" : sourceLabel(id);
}

/// 定价快照来源状态（`token_pricing_status` / `token_pricing_refresh` 同形，camelCase）。
export interface TokenPricingStatus {
  /// 快照来源：embedded（内嵌）/ cache（联网缓存）；pinned / override 仅为 UI 标签保留值。
  source: string;
  /// 生效快照抓取时间（UTC epoch ms）：缓存 = 文件 mtime，内嵌 = 内嵌抓取时间；缺失 null。
  updatedAt: number | null;
  snapshotModels: number;
  /// 内嵌快照抓取时间（UTC epoch ms）。
  embeddedCapturedAt: number;
  cachePath: string | null;
  pinnedCount: number;
  overrideCount: number;
  overrideError: string | null;
  snapshotError: string | null;
  refreshing: boolean;
  /// 最近一次手动刷新失败的中文原因；成功后清空。
  error: string | null;
}
