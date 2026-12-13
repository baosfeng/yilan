/// 额度命令契约（docs/12-M5契约.md「Tauri 命令」节），字段全部 snake_case、逐字照契约。
/// 后端并行开发中：UI 只认这一份字段名，不另造第二套。

export type BillingRange = "24h" | "7d" | "30d";
export type InstanceState = "ok" | "unconfigured" | "loading" | "error" | "stale";
export type WindowLevel = "normal" | "warn" | "danger" | "unavailable";

/// 契约冻结的六个结构之一。
export interface BillingSnapshot {
  generated_ms: number;
  /// 锁屏 / 休眠暂停：暂停期间不发请求，但仍推快照。
  paused: boolean;
  /// 429 全局退避截止（epoch ms）；期内不请求。
  retry_after_ms: number | null;
  instances: InstanceView[];
  aggregate: Aggregate;
}

export interface InstanceView {
  id: string;
  kind: string;
  title: string;
  symbol: string;
  enabled: boolean;
  configured: boolean;
  /// visible = configured && enabled
  visible: boolean;
  state: InstanceState;
  error_kind: string | null;
  /// 直接展示的人话（契约：错误文案用人话，不塞堆栈）。
  error_text: string | null;
  last_success_ms: number | null;
  supports_usage: boolean;
  supports_series: boolean;
  range: BillingRange | string;
  supported_ranges: string[];
  balance: BalanceView | null;
  usage: UsageView | null;
}

export interface BalanceView {
  currency: string;
  included: IncludedView | null;
  purchased: number | null;
  windows: WindowView[];
}

export interface IncludedView {
  remaining: number;
  allowance: number;
  period: { start_ms: number; end_ms: number } | null;
}

export interface WindowView {
  id: string;
  title: string;
  /// 0..1；null = 不可得（绝不补 0）。
  remaining: number | null;
  used: number | null;
  limit: number | null;
  /// "currency" | "credits" | null
  unit: string | null;
  resets_at_ms: number | null;
  window_kind: string | null;
  duration_secs: number | null;
  cycle_id: string | null;
  badge: string | null;
  level: WindowLevel | string;
}

export interface Aggregate {
  instance_count: number;
  visible_count: number;
  window_count: number;
  unavailable_count: number;
  low_count: number;
  danger_count: number;
  exhausted_count: number;
  min_remaining: number | null;
  min_instance_id: string | null;
  next_reset_ms: number | null;
}

export interface AlertPrefs {
  exhausted: boolean;
  low: boolean;
  recovered: boolean;
  recovery: boolean;
  recovery_min_percent: number;
}

/// 契约只冻结了 `usage: Option<UsageView>`，未冻结 UsageView 的字段表；
/// 这里按契约「响应字段与用法」里 Ollama 的用量字段 + 本仓库 _ms 命名约定落地，
/// 后端落地后若字段不同，只改本文件，组件不感知。
export interface UsageTotals {
  request_count: number;
  usage_usd: number | null;
  input_tokens: number;
  cached_input_tokens: number;
  output_tokens: number;
}

export interface UsageGroup {
  id: string;
  label: string;
  request_count: number;
  usage_usd: number | null;
  input_tokens: number;
  cached_input_tokens: number;
  output_tokens: number;
}

export interface UsageBucket {
  from_ms: number;
  until_ms: number;
  /// 当前桶尚未走完（partial）：UI 不额外标注，保留给后续图表。
  partial: boolean;
  metrics: UsageTotals | null;
  groups: UsageGroup[];
}

export interface UsageView {
  range: string;
  granularity: "hour" | "day";
  from_ms: number;
  until_ms: number;
  totals: UsageTotals;
  buckets: UsageBucket[];
  groups: UsageGroup[];
}

export type CardTone = "normal" | "warn" | "danger" | "exhausted" | "unavailable";

/// 卡片状态灯：用尽 > 危险 > 偏低 > 正常；没有任何可得的窗口 → 不可得（灰）。
/// 口径与契约「告警分档」一致：None 不参与分档，0 才是用尽。
export function cardTone(instance: InstanceView): CardTone {
  if (instance.state === "unconfigured") return "unavailable";
  const balance = instance.balance;
  if (!balance) return instance.state === "error" ? "unavailable" : "unavailable";
  let min: number | null = null;
  let exhausted = false;
  for (const w of balance.windows) {
    if (w.badge && /已限流|rate-limited/i.test(w.badge)) exhausted = true;
    if (w.remaining == null || !Number.isFinite(w.remaining)) continue;
    if (w.remaining <= 0) exhausted = true;
    min = min == null ? w.remaining : Math.min(min, w.remaining);
  }
  if (exhausted) return "exhausted";
  if (min == null) {
    /// 余额型（无窗口）没有比例可判，只要有余额就按正常灯，缺数据按不可得。
    const amount = balance.included?.remaining ?? balance.purchased;
    return amount == null ? "unavailable" : "normal";
  }
  if (min < 0.2) return "danger";
  if (min < 0.5) return "warn";
  return "normal";
}

/// 收起态最多 3 列（契约：windows.len() 钳到 1–3）。
export function collapsedWindows(instance: InstanceView): WindowView[] {
  const windows = instance.balance?.windows ?? [];
  return windows.slice(0, 3);
}

/// 收起态放不下（窗口 >3）或有用量明细时才给展开箭头；否则展开没有新内容。
export function isExpandable(instance: InstanceView): boolean {
  if (instance.state === "unconfigured" || instance.state === "error") return false;
  const windows = instance.balance?.windows.length ?? 0;
  return windows > 3 || (instance.supports_usage && !!instance.usage);
}

export const RANGE_LABEL: Record<string, string> = {
  "24h": "24 小时",
  "7d": "7 天",
  "30d": "30 天",
};
