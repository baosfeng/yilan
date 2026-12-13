/// Token 页 DEV mock：后端命令并行开发中，浏览器打开 ?tab=token 即走这里。
/// 数据形状严格按 docs/10-M4契约.md；空缺口径用 null 表达（不补 0）。
import type {
  TokenBucket,
  TokenBucketDetail,
  TokenCacheDetail,
  TokenDetail,
  TokenDetailKind,
  TokenDimension,
  TokenDistroRow,
  TokenHourlyDetail,
  TokenRange,
  TokenSnapshot,
  TokenStatus,
  TokenTrendDetail,
  TokenUsage,
} from "./types";
import { hitRate, usageTotal } from "./types";

const SHANGHAI_OFFSET = 8 * 3600 * 1000;
const DAY_MS = 86400000;
const HOUR_MS = 3600000;
const SPARK_DAYS = 14;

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
  const activeFrom = 7;
  const activeTo = Math.max(activeFrom, currentHour);
  let weightSum = 0;
  for (let hour = activeFrom; hour <= activeTo; hour += 1) weightSum += HOUR_WEIGHTS[hour];
  const dayStart = shanghaiDayStart(now);
  const dayStartYesterday = dayStart - DAY_MS;
  const series: TokenBucket[] = [];
  const previous: TokenBucket[] = [];
  for (let hour = 0; hour < 24; hour += 1) {
    const start = dayStart + hour * HOUR_MS;
    const label = `${String(hour).padStart(2, "0")}:00`;
    const weight = HOUR_WEIGHTS[hour];
    const inWindow = hour <= currentHour && hour >= activeFrom && weight > 0;
    /// 每小时都有数据太假：按噪声抽掉约 1/5 的小时，验证折线断点 / 空列。
    const present = inWindow && noise(hour, 71) > 0.18;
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
      usage: yesterday && hour <= currentHour && noise(hour, 71) > 0.18 && weight > 0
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
    return {
      key: profile.key,
      label: profile.label,
      color_index: index,
      usage,
      requests: Math.round(totalRequests * profile.share * jitter),
      sessions: Math.max(1, Math.round((profile.sessions / 30) * ((30 - gapCount) / 30))),
      share: ratio(usageTotal(usage), whole),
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

function emptyMode(): boolean {
  if (typeof window === "undefined") return false;
  return new URLSearchParams(window.location.search).get("token_mock") === "empty";
}

function emptySnapshot(range: TokenRange, dimension: TokenDimension): TokenSnapshot {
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
    totals: totalsOf(zero(), 0),
    previous: totalsOf(zero(), 0),
    cache_hit_rate: null,
    cache_hit_rate_previous: null,
    series,
    previous_series: series.map((bucket) => ({ ...bucket })),
    distro: dimension === "project" ? [] : [],
    summary: { usage: zero(), requests: 0, sessions: 0 },
    sparklines: { uncached_in: [], output: [], cache_read: [], requests: [] },
  };
}

export async function mockSnapshot(range: TokenRange, dimension: TokenDimension): Promise<TokenSnapshot> {
  const now = Date.now();
  if (emptyMode()) return emptySnapshot(range, dimension);
  const { series, previous } = range === "today"
    ? todayBuckets(now)
    : dayBuckets(range === "days7" ? 7 : 30, now);
  const totals = sumSeries(series);
  const previousTotals = sumSeries(previous);
  const requests = sumRequests(series);
  const previousRequests = sumRequests(previous);
  const profiles = dimension === "project" ? PROJECTS : MODELS;
  const gapCount = series.filter((bucket) => !bucket.usage).length;
  return {
    range,
    generated_ms: now,
    totals: totalsOf(totals, requests),
    previous: totalsOf(previousTotals, previousRequests),
    cache_hit_rate: hitRate(totals),
    cache_hit_rate_previous: hitRate(previousTotals),
    series,
    previous_series: previous,
    distro: distroRows(profiles, totals, requests, dimension === "project" ? 101 : 211, gapCount),
    summary: { usage: totals, requests, sessions: 2548 - gapCount * 12 },
    sparklines: {
      uncached_in: sparkline(0),
      output: sparkline(1),
      cache_read: sparkline(2),
      requests: sparkline(3),
    },
  };
}

export async function mockDetail(
  kind: TokenDetailKind,
  range: TokenRange,
  bucket = 0,
): Promise<TokenDetail> {
  const snapshot = await mockSnapshot(range, "project");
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
    const models = MODELS.slice(0, 3).map((profile, order) => ({
      label: profile.label,
      usage: {
        uncached_in: Math.round((item.usage?.uncached_in ?? 0) * profile.share * 1.8),
        output: Math.round((item.usage?.output ?? 0) * profile.share * 1.8),
        cache_read: Math.round((item.usage?.cache_read ?? 0) * profile.share * 1.8),
        cache_write: 0,
      },
      share: 0.42 - order * 0.11,
    }));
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
