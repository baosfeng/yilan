/// Token 页 DEV mock：后端命令并行开发中，浏览器打开 ?tab=token 即走这里。
/// 数据形状严格按 docs/10-M4契约.md；空缺口径用 null 表达（不补 0）。
import type {
  TokenBucket,
  TokenBucketDetail,
  TokenBlockReport,
  TokenBlockTotals,
  TokenCacheDetail,
  TokenCostTotals,
  TokenDetail,
  TokenDetailKind,
  TokenDimension,
  TokenDistroRow,
  TokenHourlyDetail,
  TokenPricingStatus,
  TokenRange,
  TokenSnapshot,
  TokenSourceRow,
  TokenStatus,
  TokenTrendDetail,
  TokenUsage,
} from "./types";
import { hitRate, usageTotal } from "./types";

const SHANGHAI_OFFSET = 8 * 3600 * 1000;
const DAY_MS = 86400000;
const HOUR_MS = 3600000;
const SPARK_DAYS = 14;
const BLOCK_MS = 5 * HOUR_MS;
/// 与后端内嵌定价表同源（USD / 百万 token，deepseek-v4.1-flash）。
const MOCK_PRICE = { input: 0.3, output: 1.2, cache_read: 0.006 };

/// 今日无会话的小时 / 无会话的日期（相对今天的天数）。
const GAP_DAYS = new Set([3, 9, 10, 11, 17, 18, 19, 20, 21]);
/// 小时活跃权重：凌晨基本无会话，工作日白天为主（和为 1 前先归一化）。
const HOUR_WEIGHTS = [
  0, 0, 0, 0, 0, 0, 0, 0.2, 0.7, 1.6, 2.6, 3.2, 2.4, 1.7,
  2.9, 3.5, 2.7, 2.0, 1.5, 1.1, 0.8, 0.6, 0.35, 0.15,
];

function noise(offset: number, salt: number): number {
  let h = (Math.imul(offset + 1, 2654435761) + Math.imul(salt + 7, 40503)) >>> 0;
  h ^= h >>> 13;
  h = Math.imul(h, 1274126177) >>> 0;
  h ^= h >>> 16;
  return (h >>> 0) / 4294967296;
}

function shanghaiDayStart(ms: number): number {
  return Math.floor((ms + SHANGHAI_OFFSET) / DAY_MS) * DAY_MS - SHANGHAI_OFFSET;
}

function shanghaiHour(ms: number): number {
  return new Date(ms + SHANGHAI_OFFSET).getUTCHours();
}

function zero(): TokenUsage {
  return { uncached_in: 0, output: 0, cache_read: 0, cache_write: 0 };
}

/// 金额：四段价分别乘（USD）；与 `yilan-core::token::cost` 同一口径。
function costOf(usage: TokenUsage): number {
  return (
    (usage.uncached_in * MOCK_PRICE.input +
      usage.output * MOCK_PRICE.output +
      usage.cache_read * MOCK_PRICE.cache_read +
      usage.cache_write * MOCK_PRICE.input) /
    1_000_000
  );
}

function costTotalsOf(usage: TokenUsage, events: number): TokenCostTotals {
  return {
    input: (usage.uncached_in * MOCK_PRICE.input) / 1_000_000,
    output: (usage.output * MOCK_PRICE.output) / 1_000_000,
    cache_read: (usage.cache_read * MOCK_PRICE.cache_read) / 1_000_000,
    cache_write: (usage.cache_write * MOCK_PRICE.input) / 1_000_000,
    total: costOf(usage),
    cache_saved:
      (usage.cache_read * Math.max(0, MOCK_PRICE.input - MOCK_PRICE.cache_read)) / 1_000_000,
    priced_events: events,
    unpriced_events: 0,
  };
}

/// 5 小时块起点：本地时间整点对齐（与后端 `blocks::block_start_ms` 同口径）。
function blockStartMs(ms: number): number {
  const local = ms + SHANGHAI_OFFSET;
  return Math.floor(local / BLOCK_MS) * BLOCK_MS - SHANGHAI_OFFSET;
}

function slotLabel(ms: number): string {
  return `${String(shanghaiHour(ms)).padStart(2, "0")}:00`;
}

function blockRangeLabel(start: number): string {
  const next = start + BLOCK_MS;
  const crosses = shanghaiDayStart(start) !== shanghaiDayStart(next - 1);
  return `${slotLabel(start)}–${crosses ? "次日 " : ""}${slotLabel(next)}`;
}

/// 5 小时块 mock：块内逐小时按噪声切分，burn rate 取最近 30 分钟的合成值。
function mockBlocks(now: number): TokenBlockReport {
  const start = blockStartMs(now);
  const end = start + BLOCK_MS;
  const hours = Array.from({ length: 5 }, (_, index) => {
    const hourStart = start + index * HOUR_MS;
    const live = hourStart <= now && noise(index, 131) > 0.22;
    const scale = 0.04 + noise(index, 137) * 0.09;
    const usage: TokenUsage | null = live
      ? {
          uncached_in: Math.round(330_000 * scale),
          output: Math.round(118_000 * scale),
          cache_read: Math.round(8_400_000 * scale),
          cache_write: 0,
        }
      : null;
    return {
      label: slotLabel(hourStart),
      start_ms: hourStart,
      usage,
      cost: usage ? costOf(usage) : null,
    };
  });
  const used = zero();
  let requests = 0;
  for (const hour of hours) {
    if (!hour.usage) continue;
    addInto(used, hour.usage);
    requests += Math.round(usageTotal(hour.usage) / 46_000);
  }
  const blockCost = costOf(used);
  const elapsedMs = Math.max(1, now - start);
  const remainingMs = Math.max(0, end - now);
  const recentTokens = used && usageTotal(used) > 0 ? usageTotal(used) * 0.19 : 0;
  const burnTokensPerMin = recentTokens > 0 ? recentTokens / 30 : null;
  const burnCostPerHour = recentTokens > 0 ? (blockCost * 0.19) / 0.5 : null;
  const previousTokens = Math.round(usageTotal(used) * 0.72);
  const previousUsage: TokenUsage = {
    uncached_in: Math.round(previousTokens * 0.021),
    output: Math.round(previousTokens * 0.012),
    cache_read: Math.round(previousTokens * 0.967),
    cache_write: 0,
  };
  return {
    start_ms: start,
    end_ms: end,
    label: blockRangeLabel(start),
    elapsed_ms: elapsedMs,
    remaining_ms: remainingMs,
    totals: {
      usage: used,
      requests,
      sessions: 4,
      cost: requests > 0 ? blockCost : null,
    },
    previous:
      previousTokens > 0
        ? {
            usage: previousUsage,
            requests: Math.round(previousTokens / 46_000),
            sessions: 3,
            cost: costOf(previousUsage),
          }
        : null,
    hours,
    burn_window_ms: Math.min(30 * 60_000, elapsedMs),
    burn_tokens_per_min: burnTokensPerMin,
    burn_cost_per_hour: burnCostPerHour,
    projected_tokens:
      burnTokensPerMin == null
        ? null
        : usageTotal(used) + burnTokensPerMin * (remainingMs / 60_000),
    projected_cost:
      burnCostPerHour == null
        ? null
        : blockCost + (burnCostPerHour * remainingMs) / HOUR_MS,
    unpriced_events: 0,
  };
}

/// 某「天前」的一日用量：命中率 97.5%–99.2%，与未缓存输入自洽（缓存读由此反推）。
function dayUsage(daysAgo: number): TokenUsage | null {
  if (GAP_DAYS.has(((daysAgo % 60) + 60) % 60)) return null;
  const base = 2.7e6 + noise(daysAgo, 11) * 5.1e6;
  const hit = 0.9755 + noise(daysAgo, 23) * 0.0165;
  const uncached = Math.round(base);
  const cache = Math.round((base * hit) / (1 - hit));
  const output = Math.round(base * (0.33 + noise(daysAgo, 37) * 0.18));
  return { uncached_in: uncached, output, cache_read: cache, cache_write: 0 };
}

function dayRequests(daysAgo: number, usage: TokenUsage | null): number {
  if (!usage) return 0;
  return Math.round(usage.uncached_in / (430 + noise(daysAgo, 53) * 290));
}

function addInto(target: TokenUsage, part: TokenUsage): void {
  target.uncached_in += part.uncached_in;
  target.output += part.output;
  target.cache_read += part.cache_read;
  target.cache_write += part.cache_write;
}

function sumSeries(buckets: TokenBucket[]): TokenUsage {
  const total = zero();
  for (const bucket of buckets) if (bucket.usage) addInto(total, bucket.usage);
  return total;
}

function sumRequests(buckets: TokenBucket[]): number {
  return buckets.reduce((sum, bucket) => sum + bucket.requests, 0);
}

/// 今日 24 小时桶：已过小时按权重切分当日用量，未到的小时留 null（空列）。
function todayBuckets(now: number): { series: TokenBucket[]; previous: TokenBucket[] } {
  const usage = dayUsage(0);
  const yesterday = dayUsage(1);
  const requests = dayRequests(0, usage);
  const yesterdayRequests = dayRequests(1, yesterday);
  const currentHour = shanghaiHour(now);
  /// 凌晨（00:00–06:59）：当日尚未进入白天活跃时段，若仍按 HOUR_WEIGHTS 则整窗全空；
  /// 开发 mock 的「今日」在凌晨用已过小时均分当日用量，保证主屏 / 详情在任何时刻都有可验收的真实形状数据。
  const early = currentHour < 7;
  const activeFrom = 7;
  const activeTo = Math.max(activeFrom, currentHour);
  let weightSum = 0;
  if (early) {
    for (let hour = 0; hour <= currentHour; hour += 1) weightSum += 1;
  } else {
    for (let hour = activeFrom; hour <= activeTo; hour += 1) weightSum += HOUR_WEIGHTS[hour];
  }
  const dayStart = shanghaiDayStart(now);
  const dayStartYesterday = dayStart - DAY_MS;
  const series: TokenBucket[] = [];
  const previous: TokenBucket[] = [];
  for (let hour = 0; hour < 24; hour += 1) {
    const start = dayStart + hour * HOUR_MS;
    const label = `${String(hour).padStart(2, "0")}:00`;
    const weight = early ? 1 : HOUR_WEIGHTS[hour];
    const inWindow = hour <= currentHour && (early || (hour >= activeFrom && weight > 0));
    /// 每小时都有数据太假：按噪声抽掉约 1/5 的小时，验证折线断点 / 空列（凌晨只有已过小时，保留它们）。
    const present = inWindow && (early || noise(hour, 71) > 0.18);
    const share = weightSum > 0 ? weight / weightSum : 0;
    series.push({
      label,
      start_ms: start,
      usage: present && usage
        ? {
            uncached_in: Math.round(usage.uncached_in * share),
            output: Math.round(usage.output * share),
            cache_read: Math.round(usage.cache_read * share * (0.982 + noise(hour, 91) * 0.036)),
            cache_write: 0,
          }
        : null,
      requests: present ? Math.round(requests * share) : 0,
      previous: yesterday && hour <= currentHour
        ? {
            uncached_in: Math.round((yesterday.uncached_in * share) / 1.04),
            output: Math.round((yesterday.output * share) / 1.04),
            cache_read: Math.round((yesterday.cache_read * share) / 1.04),
            cache_write: 0,
          }
        : null,
    });
    previous.push({
      label,
      start_ms: dayStartYesterday + hour * HOUR_MS,
      usage: yesterday && hour <= currentHour && (early || (noise(hour, 71) > 0.18 && weight > 0))
        ? {
            uncached_in: Math.round(yesterday.uncached_in * share),
            output: Math.round(yesterday.output * share),
            cache_read: Math.round(yesterday.cache_read * share),
            cache_write: 0,
          }
        : null,
      requests: yesterday ? Math.round(yesterdayRequests * share) : 0,
      previous: null,
    });
  }
  return { series, previous };
}

function dayBuckets(days: number, now: number): { series: TokenBucket[]; previous: TokenBucket[] } {
  const start = shanghaiDayStart(now);
  const series: TokenBucket[] = [];
  const previous: TokenBucket[] = [];
  for (let index = days - 1; index >= 0; index -= 1) {
    const ms = start - index * DAY_MS;
    const usage = dayUsage(index);
    series.push({
      label: labelForDay(ms),
      start_ms: ms,
      usage,
      requests: dayRequests(index, usage),
      previous: usage ? dayUsage(index + days) : null,
    });
  }
  for (let index = days * 2 - 1; index >= days; index -= 1) {
    const ms = start - index * DAY_MS;
    const usage = dayUsage(index);
    previous.push({ label: labelForDay(ms), start_ms: ms, usage, requests: dayRequests(index, usage), previous: null });
  }
  return { series, previous };
}

function labelForDay(ms: number): string {
  const date = new Date(ms + SHANGHAI_OFFSET);
  return `${String(date.getUTCMonth() + 1).padStart(2, "0")}-${String(date.getUTCDate()).padStart(2, "0")}`;
}

function totalsOf(usage: TokenUsage, requests: number) {
  return { usage, requests };
}

function ratio(part: number, whole: number): number {
  return whole > 0 ? part / whole : 0;
}

interface Profile {
  key: string;
  label: string;
  share: number;
  sessions: number;
}

/// 与 Swift 版同一份数据源的量级：项目 / 模型 Top 8 + 其余（分母为窗口全量）。
const PROJECTS: Profile[] = [
  { key: "my-dsh-plugins", label: "my-dsh-plugins", share: 0.366, sessions: 576 },
  { key: "android-monitor", label: "android-monitor", share: 0.121, sessions: 182 },
  { key: "skills", label: "skills", share: 0.086, sessions: 190 },
  { key: "toolbar", label: "toolbar", share: 0.066, sessions: 57 },
  { key: "ssh-docs", label: "ssh-docs", share: 0.045, sessions: 9 },
  { key: "yilan", label: "yilan", share: 0.038, sessions: 21 },
  { key: "open-design", label: "open-design", share: 0.031, sessions: 34 },
  { key: "dsh-plugins", label: "dsh-plugins", share: 0.028, sessions: 47 },
];

const MODELS: Profile[] = [
  { key: "deepseek-account/deepseek-flash", label: "deepseek-account/deepseek-flash", share: 0.221, sessions: 604 },
  { key: "ollama/deepseek-v4.1-flash", label: "ollama/deepseek-v4.1-flash", share: 0.178, sessions: 318 },
  { key: "ollama-flash/deepseek-v4.1-flash:cloud", label: "ollama-flash/deepseek-v4.1-flash:cloud", share: 0.142, sessions: 176 },
  { key: "opencode-go/deepseek-flash", label: "opencode-go/deepseek-flash", share: 0.121, sessions: 204 },
  { key: "deepseek-official/deepseek-flash", label: "deepseek-official/deepseek-flash", share: 0.096, sessions: 153 },
  { key: "opencode-go/kimi-k2", label: "opencode-go/kimi-k2", share: 0.052, sessions: 61 },
  { key: "ollama/qwen3-coder", label: "ollama/qwen3-coder", share: 0.034, sessions: 44 },
  { key: "open-design/gpt-5", label: "open-design/gpt-5", share: 0.027, sessions: 28 },
];

/// 会话维度：标签 = 「项目名 · 会话 id 前 8 位」（与后端 `session_label` 一致）。
const SESSIONS: Profile[] = [
  { key: "0e95a01f-f4c0-4e00-8385-1c5ed2d13751", label: "look · 0e95a01f", share: 0.284, sessions: 1 },
  { key: "bc0defc1-53ef-49e2-9e03-026bac23b92d", label: "look · bc0defc1", share: 0.196, sessions: 1 },
  { key: "7c31aa4e-2b18-4a6f-9d10-5f3c8e2a4107", label: "my-dsh-plugins · 7c31aa4e", share: 0.152, sessions: 1 },
  { key: "2b6588c7-d4b0-46bd-98d8-d33efa5bf67e", label: "dsh-game · 2b6588c7", share: 0.118, sessions: 1 },
  { key: "91d5f003-8a2b-4d55-b0e7-1c9a2f6d4471", label: "android-monitor · 91d5f003", share: 0.087, sessions: 1 },
  { key: "4a7e2c19-6d34-49c1-8b02-e7a1f5c93b60", label: "skills · 4a7e2c19", share: 0.061, sessions: 1 },
  { key: "c08b6a72-1f47-42de-a9b5-36e8d20714cc", label: "open-design · c08b6a72", share: 0.048, sessions: 1 },
  { key: "ff2d9301-5c68-4b3a-9e72-8d4062b1af35", label: "toolbar · ff2d9301", share: 0.035, sessions: 1 },
];

function distroRows(profiles: Profile[], totals: TokenUsage, totalRequests: number, seed: number, gapCount: number): TokenDistroRow[] {
  const whole = usageTotal(totals);
  return profiles.map((profile, index) => {
    const jitter = 0.94 + noise(index, seed) * 0.12;
    const usage: TokenUsage = {
      uncached_in: Math.round(totals.uncached_in * profile.share * jitter),
      output: Math.round(totals.output * profile.share * jitter),
      cache_read: Math.round(totals.cache_read * profile.share * jitter),
      cache_write: 0,
    };
    /// 命名里带 :cloud / kimi / qwen / gpt 的模型在我们定价表里没有条目 → 成本 null。
    const priced =
      !profile.key.includes(":cloud") &&
      !profile.key.includes("kimi") &&
      !profile.key.includes("qwen") &&
      !profile.key.includes("gpt-5");
    return {
      key: profile.key,
      label: profile.label,
      color_index: index,
      usage,
      requests: Math.round(totalRequests * profile.share * jitter),
      sessions: Math.max(1, Math.round((profile.sessions / 30) * ((30 - gapCount) / 30))),
      share: ratio(usageTotal(usage), whole),
      cost: priced ? costOf(usage) : null,
    };
  });
}

function sparkline(days: number): number[] {
  const values: number[] = [];
  for (let index = SPARK_DAYS - 1; index >= 0; index -= 1) {
    const usage = dayUsage(index);
    values.push(usage ? (days === 0 ? usage.uncached_in : usage.output) : 0);
  }
  return values;
}

export const mockTokenStatus: TokenStatus = {
  available: true,
  error: null,
  indexing: false,
  indexed_files: 2548,
  total_files: 2548,
  event_count: 72683,
  last_scan_ms: Date.now() - 42_000,
};

/// 定价快照 mock：固定内嵌口径（2026-12-16 / 5152 模型 / 钉值 6），不联网、不随时间变化。
export const mockTokenPricingStatus: TokenPricingStatus = {
  source: "embedded",
  updatedAt: 1797425593016,
  snapshotModels: 5152,
  embeddedCapturedAt: 1797425593016,
  cachePath: "~/Library/Application Support/yilan/pricing.litellm.json",
  pinnedCount: 6,
  overrideCount: 0,
  overrideError: null,
  snapshotError: null,
  refreshing: false,
  error: null,
};

/// mock 的读取与刷新返回同一固定状态（不假装联网成功更新了时间）。
export async function mockPricingStatus(): Promise<TokenPricingStatus> {
  return { ...mockTokenPricingStatus };
}

export async function mockPricingRefresh(): Promise<TokenPricingStatus> {
  return { ...mockTokenPricingStatus };
}

/// 来源切换条的 mock 切分（与后端 sources 字段同形；份额和为 1）。
const SOURCE_SPLITS = [
  { id: "dsh", label: "DSH", share: 0.55, priced: true },
  { id: "claude-code", label: "Claude Code", share: 0.22, priced: false },
  { id: "codex", label: "Codex", share: 0.09, priced: false },
  { id: "opencode", label: "OpenCode", share: 0.05, priced: false },
  { id: "gemini", label: "Gemini CLI", share: 0.04, priced: false },
  { id: "copilot", label: "GitHub Copilot CLI", share: 0.03, priced: false },
  { id: "openclaw", label: "OpenClaw", share: 0.02, priced: false },
];

function scaleUsage(usage: TokenUsage, factor: number): TokenUsage {
  return {
    uncached_in: Math.round(usage.uncached_in * factor),
    output: Math.round(usage.output * factor),
    cache_read: Math.round(usage.cache_read * factor),
    cache_write: Math.round(usage.cache_write * factor),
  };
}

function scaleTotals(totals: { usage: TokenUsage; requests: number }, factor: number) {
  return { usage: scaleUsage(totals.usage, factor), requests: Math.round(totals.requests * factor) };
}

function scaleCost(cost: TokenCostTotals | null, factor: number): TokenCostTotals | null {
  if (!cost) return null;
  return {
    input: cost.input * factor,
    output: cost.output * factor,
    cache_read: cost.cache_read * factor,
    cache_write: cost.cache_write * factor,
    total: cost.total * factor,
    cache_saved: cost.cache_saved * factor,
    priced_events: Math.round(cost.priced_events * factor),
    unpriced_events: Math.round(cost.unpriced_events * factor),
  };
}

function sourceRowsFor(usage: TokenUsage, requests: number, sessions: number, pricedFactor: number): TokenSourceRow[] {
  return SOURCE_SPLITS.map((split) => {
    const part = scaleUsage(usage, split.share);
    const partRequests = Math.round(requests * split.share);
    const priced = split.priced && pricedFactor > 0;
    return {
      source: split.id,
      label: split.label,
      totals: { usage: part, requests: partRequests },
      sessions: Math.max(1, Math.round(sessions * split.share)),
      cost: priced ? costOf(part) * pricedFactor : null,
      unpriced_requests: split.priced ? Math.round(partRequests * (1 - pricedFactor)) : partRequests,
    };
  }).sort((left, right) => usageTotal(right.totals.usage) - usageTotal(left.totals.usage));
}

/// 空窗口的 5h 块：无会话、无 burn / 预测（与空快照口径一致，不借 mockBlocks 的假数）。
function emptyBlocks(now: number): TokenBlockReport {
  const start = blockStartMs(now);
  const end = start + BLOCK_MS;
  return {
    start_ms: start,
    end_ms: end,
    label: blockRangeLabel(start),
    elapsed_ms: Math.max(1, now - start),
    remaining_ms: Math.max(0, end - now),
    totals: { usage: zero(), requests: 0, sessions: 0, cost: null },
    previous: null,
    hours: Array.from({ length: 5 }, (_, index) => ({
      label: slotLabel(start + index * HOUR_MS),
      start_ms: start + index * HOUR_MS,
      usage: null,
      cost: null,
    })),
    burn_window_ms: 0,
    burn_tokens_per_min: null,
    burn_cost_per_hour: null,
    projected_tokens: null,
    projected_cost: null,
    unpriced_events: 0,
  };
}

function emptyMode(): boolean {
  if (typeof window === "undefined") return false;
  return new URLSearchParams(window.location.search).get("token_mock") === "empty";
}

function emptySnapshot(range: TokenRange, dimension: TokenDimension, source = "all"): TokenSnapshot {
  const days = range === "today" ? 24 : range === "days7" ? 7 : 30;
  const now = Date.now();
  const series: TokenBucket[] = Array.from({ length: days }, (_, index) => ({
    label: range === "today" ? `${String(index).padStart(2, "0")}:00` : `D-${days - 1 - index}`,
    start_ms: now - (days - 1 - index) * HOUR_MS,
    usage: null,
    requests: 0,
    previous: null,
  }));
  return {
    range,
    generated_ms: now,
    source,
    sources: [],
    totals: totalsOf(zero(), 0),
    previous: totalsOf(zero(), 0),
    cache_hit_rate: null,
    cache_hit_rate_previous: null,
    series,
    previous_series: series.map((bucket) => ({ ...bucket })),
    distro: dimension === "project" ? [] : [],
    summary: { usage: zero(), requests: 0, sessions: 0 },
    sparklines: { uncached_in: [], output: [], cache_read: [], requests: [] },
    cost: null,
    cost_previous: null,
    cost_currency: "USD",
    unpriced_models: [],
    blocks: emptyBlocks(now),
  };
}

export async function mockSnapshot(
  range: TokenRange,
  dimension: TokenDimension,
  source = "all",
): Promise<TokenSnapshot> {
  const now = Date.now();
  if (emptyMode()) return emptySnapshot(range, dimension, source);
  const { series, previous } = range === "today"
    ? todayBuckets(now)
    : dayBuckets(range === "days7" ? 7 : 30, now);
  const totals = sumSeries(series);
  const previousTotals = sumSeries(previous);
  const requests = sumRequests(series);
  const previousRequests = sumRequests(previous);
  const profiles = dimension === "project" ? PROJECTS : dimension === "model" ? MODELS : SESSIONS;
  const gapCount = series.filter((bucket) => !bucket.usage).length;
  const unpricedModels =
    dimension === "model"
      ? ["opencode-go/kimi-k2", "ollama/qwen3-coder", "open-design/gpt-5"]
      : dimension === "project"
        ? ["ollama-flash/deepseek-v4.1-flash:cloud"]
        : [];
  /// 成本按 96% 可定价（余下是未定价模型），与行级 cost 的口径一致。
  const pricedUsage: TokenUsage = {
    uncached_in: Math.round(totals.uncached_in * 0.96),
    output: Math.round(totals.output * 0.96),
    cache_read: Math.round(totals.cache_read * 0.96),
    cache_write: totals.cache_write,
  };
  const previousPriced: TokenUsage = {
    uncached_in: Math.round(previousTotals.uncached_in * 0.96),
    output: Math.round(previousTotals.output * 0.96),
    cache_read: Math.round(previousTotals.cache_read * 0.96),
    cache_write: previousTotals.cache_write,
  };
  const full: TokenSnapshot = {
    range,
    generated_ms: now,
    source: "all",
    sources: sourceRowsFor(totals, requests, 2548 - gapCount * 12, requests > 0 ? 0.96 : 0),
    totals: totalsOf(totals, requests),
    previous: totalsOf(previousTotals, previousRequests),
    cache_hit_rate: hitRate(totals),
    cache_hit_rate_previous: hitRate(previousTotals),
    series,
    previous_series: previous,
    distro: distroRows(profiles, totals, requests, dimension === "project" ? 101 : dimension === "model" ? 211 : 307, gapCount),
    summary: { usage: totals, requests, sessions: 2548 - gapCount * 12 },
    sparklines: {
      uncached_in: sparkline(0),
      output: sparkline(1),
      cache_read: sparkline(2),
      requests: sparkline(3),
    },
    cost: requests > 0 ? costTotalsOf(pricedUsage, requests) : null,
    cost_previous: previousRequests > 0 ? costTotalsOf(previousPriced, previousRequests) : null,
    cost_currency: "USD",
    unpriced_models: unpricedModels,
    blocks: mockBlocks(now),
  };
  if (source === "all") return full;
  return filterSnapshot(full, source);
}

function filterBlocks(blocks: TokenBlockReport, factor: number, priced: boolean): TokenBlockReport {
  const scaleBlockTotals = (totals: TokenBlockTotals): TokenBlockTotals => ({
    usage: scaleUsage(totals.usage, factor),
    requests: Math.round(totals.requests * factor),
    sessions: Math.max(0, Math.round(totals.sessions * factor)),
    cost: priced && totals.cost != null ? totals.cost * factor : null,
  });
  return {
    ...blocks,
    totals: scaleBlockTotals(blocks.totals),
    previous: blocks.previous ? scaleBlockTotals(blocks.previous) : null,
    hours: blocks.hours.map((hour) => ({
      ...hour,
      usage: hour.usage ? scaleUsage(hour.usage, factor) : null,
      cost: priced && hour.cost != null ? hour.cost * factor : null,
    })),
    burn_tokens_per_min:
      blocks.burn_tokens_per_min == null ? null : blocks.burn_tokens_per_min * factor,
    burn_cost_per_hour: priced && blocks.burn_cost_per_hour != null ? blocks.burn_cost_per_hour * factor : null,
    projected_tokens: blocks.projected_tokens == null ? null : blocks.projected_tokens * factor,
    projected_cost: priced && blocks.projected_cost != null ? blocks.projected_cost * factor : null,
    unpriced_events: priced ? Math.round(blocks.unpriced_events * factor) : Math.round(blocks.totals.requests * factor),
  };
}

/// mock 的来源筛选：按固定份额缩放（只为离屏验收切换交互，数字非真实）。
function filterSnapshot(full: TokenSnapshot, source: string): TokenSnapshot {
  const split = SOURCE_SPLITS.find((item) => item.id === source);
  if (!split) return full;
  const factor = split.share;
  const totals = scaleTotals(full.totals, factor);
  const previous = scaleTotals(full.previous, factor);
  const cost = full.cost ? scaleCost(full.cost, factor) : null;
  const costPrevious = full.cost_previous ? scaleCost(full.cost_previous, factor) : null;
  const sessions = Math.max(0, Math.round(full.summary.sessions * factor));
  return {
    ...full,
    source,
    totals,
    previous,
    cache_hit_rate: hitRate(totals.usage),
    cache_hit_rate_previous: hitRate(previous.usage),
    series: full.series.map((bucket) => ({
      ...bucket,
      usage: bucket.usage ? scaleUsage(bucket.usage, factor) : null,
      requests: Math.round(bucket.requests * factor),
      previous: bucket.previous ? scaleUsage(bucket.previous, factor) : null,
    })),
    previous_series: full.previous_series.map((bucket) => ({
      ...bucket,
      usage: bucket.usage ? scaleUsage(bucket.usage, factor) : null,
      requests: Math.round(bucket.requests * factor),
    })),
    distro: full.distro.map((row) => ({
      ...row,
      usage: scaleUsage(row.usage, factor),
      requests: Math.round(row.requests * factor),
      sessions: Math.max(1, Math.round(row.sessions * factor)),
      cost: split.priced && row.cost != null ? row.cost * factor : null,
    })),
    summary: { usage: totals.usage, requests: totals.requests, sessions },
    sparklines: {
      uncached_in: full.sparklines.uncached_in.map((value) => Math.round(value * factor)),
      output: full.sparklines.output.map((value) => Math.round(value * factor)),
      cache_read: full.sparklines.cache_read.map((value) => Math.round(value * factor)),
      requests: full.sparklines.requests.map((value) => Math.round(value * factor)),
    },
    cost: split.priced ? cost : null,
    cost_previous: split.priced ? costPrevious : null,
    unpriced_models: split.priced
      ? full.unpriced_models
      : source === "claude-code"
        ? ["claude-sonnet-4-5", "claude-opus-4-1"]
        : source === "codex"
          ? ["gpt-5-codex"]
          : ["qwen3-coder", "kimi-k2"],
    blocks: filterBlocks(full.blocks, factor, split.priced),
  };
}

export async function mockDetail(
  kind: TokenDetailKind,
  range: TokenRange,
  bucket = 0,
  source = "all",
): Promise<TokenDetail> {
  const snapshot = await mockSnapshot(range, "project", source);
  const now = Date.now();
  if (kind === "cache") {
    const rates = snapshot.series.map((item) => hitRate(item.usage));
    const detail: TokenCacheDetail = {
      kind: "cache",
      range,
      hit_rate: snapshot.cache_hit_rate,
      previous_hit_rate: snapshot.cache_hit_rate_previous,
      usage: snapshot.totals.usage,
      series: rates,
      labels: snapshot.series.map((item) => item.label),
      valid_buckets: rates.filter((rate) => rate != null).length,
      total_buckets: rates.length,
      compare_label: range === "today" ? "昨日同时段" : range === "days7" ? "前 7 天" : "前 30 天",
      compare_note:
        range === "today"
          ? "对照昨日 00:00 至同一时刻；只回溯 33 天，更早无数据。"
          : `对照同长度前一段，前一段通常只有部分天有数据。`,
      saved_ratio:
        snapshot.totals.usage.uncached_in > 0
          ? snapshot.totals.usage.cache_read / snapshot.totals.usage.uncached_in
          : null,
    };
    return detail;
  }
  if (kind === "bucket") {
    /// 契约的 bucket 是桶起始 epoch ms；找不到（0 / 越界）时回落到第一桶。
    const found = snapshot.series.findIndex((item) => item.start_ms === bucket);
    const index = Math.max(0, Math.min(snapshot.series.length - 1, found < 0 ? 0 : found));
    const item = snapshot.series[index];
    /// 展示的 share 必须与 usage 同口径（旧 mock 用 profile.share 缩放却显示 0.42/0.31/0.20，
    /// 导致 42% 的模型只占 22% 的量；这里统一按展示份额缩放，保持原型 Top 模型的量级）。
    const modelShares = [0.42, 0.31, 0.2];
    const models = MODELS.slice(0, 3).map((profile, order) => {
      const share = modelShares[order] ?? 0.1;
      return {
        label: profile.label,
        usage: {
          uncached_in: Math.round((item.usage?.uncached_in ?? 0) * share * 1.8),
          output: Math.round((item.usage?.output ?? 0) * share * 1.8),
          cache_read: Math.round((item.usage?.cache_read ?? 0) * share * 1.8),
          cache_write: 0,
        },
        share,
      };
    });
    const detail: TokenBucketDetail = {
      kind: "bucket",
      range,
      bucket_label: item.label,
      start_ms: item.start_ms,
      usage: item.usage,
      requests: item.requests,
      previous: item.previous,
      previous_label: range === "today" ? "昨日同时段" : "上一周期同日",
      top_models: models,
    };
    return detail;
  }
  if (kind === "hourly") {
    const today = range === "today" ? snapshot.series : (await mockSnapshot("today", "project")).series;
    const detail: TokenHourlyDetail = {
      kind: "hourly",
      range,
      hours: today.map((item) => ({
        label: item.label,
        cache_read: item.usage?.cache_read ?? null,
        uncached_in: item.usage?.uncached_in ?? null,
        output: item.usage?.output ?? null,
      })),
    };
    return detail;
  }
  /// 上限 33 天：今日入口（主图卡「14 天 ›」）看 14 天，7/30 天窗口看 30/33 天。',
  const days = Math.min(33, range === "days30" ? 33 : range === "days7" ? 30 : 14);
  const start = shanghaiDayStart(now);
  const detail: TokenTrendDetail = {
    kind: "trend",
    range,
    days: Array.from({ length: days }, (_, index) => {
      const offset = days - 1 - index;
      const usage = dayUsage(offset);
      const ms = start - offset * DAY_MS;
      return {
        label: labelForDay(ms),
        date: labelForDay(ms),
        usage,
        requests: dayRequests(offset, usage),
        hit_rate: hitRate(usage),
      };
    }),
  };
  return detail;
}
