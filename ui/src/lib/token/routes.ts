/// Token 域路由参数纯逻辑：视图 / range / source / 桶索引 ↔ URL 查询。
/// 不依赖 router.svelte.ts，可直接用 node --test 跑。
import type { TokenDimension, TokenRange } from "./types.ts";
import { normalizeSourceFilter } from "./sourceFilter.ts";

export type TokenView = "overview" | "cache" | "bucket" | "hourly" | "trend" | "distro";
export type TokenDetailView = Exclude<TokenView, "overview">;
export type BucketFrom = "panel" | "hourly" | "trend" | "cache" | "distro";
export type Query = Record<string, string | undefined>;

export const TOKEN_DETAILS: readonly TokenDetailView[] = ["cache", "bucket", "hourly", "trend", "distro"];
const BUCKET_FROM: readonly BucketFrom[] = ["panel", "hourly", "trend", "cache", "distro"];

export interface TokenNavState {
  view: TokenView;
  range: TokenRange;
  source: string;
  dim?: TokenDimension;
  bucket?: number;
  day?: number;
  from?: BucketFrom;
}

export interface TokenNavTarget {
  detail: TokenDetailView | null;
  params: Query;
}

export function normalizeRange(value: string | null | undefined): TokenRange {
  return value === "days7" || value === "days30" ? value : "today";
}

export function normalizeDimension(value: string | null | undefined): TokenDimension {
  return value === "model" || value === "session" ? value : "project";
}

/// detail 优先；兼容旧深链 `?screen=distro`（历史生产 / 开发直达）。
export function resolveView(detail: string | null | undefined, screen: string | null | undefined): TokenView {
  if (detail && (TOKEN_DETAILS as readonly string[]).includes(detail)) return detail as TokenDetailView;
  return screen === "distro" ? "distro" : "overview";
}

export function parseFrom(value: string | null | undefined): BucketFrom {
  return value && (BUCKET_FROM as readonly string[]).includes(value) ? (value as BucketFrom) : "panel";
}

/// 桶 / 天索引（0-based）白名单：非负整数且在 `[0, length)` 内；否则回落默认桶
/// （今日默认 15 时，其它范围默认最新一桶，与原型一致）。
export function parseBucketIndex(raw: string | null | undefined, length: number, range: TokenRange): number {
  if (length <= 0) return 0;
  const fallback = range === "today" ? Math.min(15, length - 1) : length - 1;
  if (raw == null || !/^[0-9]+$/.test(raw)) return fallback;
  const index = Number(raw);
  return Number.isSafeInteger(index) && index >= 0 && index < length ? index : fallback;
}

/// 详情互链「14 天趋势」：今日 / 近 7 天 → 近 7 天；近 30 天 → 近 30 天（原型 trendDaysRange）。
export function trendLinkRange(range: TokenRange): TokenRange {
  return range === "days30" ? "days30" : "days7";
}

/// 规范化 URL 目标：默认值（today / all / project）不出现在 URL；
/// 兼容参数 `screen` 显式删除（值为 undefined 由 router 删除该键）。
export function buildNav(state: TokenNavState): TokenNavTarget {
  const source = normalizeSourceFilter(state.source);
  const params: Query = {
    range: state.range === "today" ? undefined : state.range,
    source: source === "all" ? undefined : source,
    dim: state.view === "distro" && state.dim && state.dim !== "project" ? state.dim : undefined,
    bucket:
      state.view === "bucket" || state.view === "hourly"
        ? state.bucket != null
          ? String(state.bucket)
          : undefined
        : undefined,
    day: state.view === "trend" && state.day != null ? String(state.day) : undefined,
    from: state.view === "bucket" ? (state.from ?? "panel") : undefined,
    screen: undefined,
  };
  return { detail: state.view === "overview" ? null : state.view, params };
}

/// 返回目标：bucket 按 `from` 回到来源详情；其余详情回总览（保留 range / source）。
export function backNav(state: TokenNavState, index = 0): TokenNavState {
  const base = { range: state.range, source: state.source };
  if (state.view === "bucket") {
    switch (state.from ?? "panel") {
      case "hourly":
        return { ...base, view: "hourly", bucket: index };
      case "trend":
        return { ...base, view: "trend", day: index };
      case "cache":
        return { ...base, view: "cache" };
      default:
        return { ...base, view: "overview" };
    }
  }
  return { ...base, view: "overview" };
}

/// bucket 详情返回按钮文案（title / Esc 提示），沿用原型。
export function backLabel(view: TokenView, from: BucketFrom | undefined): string {
  if (view !== "bucket") return "返回 Token（Esc）";
  switch (from) {
    case "hourly":
      return "返回三段明细（Esc）";
    case "trend":
      return "返回趋势明细（Esc）";
    case "cache":
      return "返回缓存命中（Esc）";
    default:
      return "返回 Token（Esc）";
  }
}

/// 从 URL 参数解析出当前视图的规范状态（供 TokenPage / 单测共用）。
export function parseNav(params: { detail?: string; screen?: string; range?: string; source?: string; dim?: string; bucket?: string; day?: string; from?: string }, length: number): TokenNavState {
  const view = resolveView(params.detail ?? null, params.screen ?? null);
  const range = normalizeRange(params.range);
  const source = normalizeSourceFilter(params.source);
  const state: TokenNavState = { view, range, source };
  if (view === "distro") state.dim = normalizeDimension(params.dim);
  if (view === "bucket" || view === "hourly") state.bucket = parseBucketIndex(params.bucket, length, range);
  if (view === "trend") state.day = parseBucketIndex(params.day, length, range);
  if (view === "bucket") state.from = parseFrom(params.from);
  return state;
}
