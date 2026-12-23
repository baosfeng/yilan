/// Token 视图模型（纯函数）：主屏 / 分布 / 小时 / 趋势 的展示数据与柱图几何。
/// 不依赖 Svelte；node --test 可直接跑。
import type {
  TokenBlockReport,
  TokenBucket,
  TokenDistroRow,
  TokenRange,
  TokenSnapshot,
  TokenSourceRow,
  TokenStatus,
  TokenUsage,
} from "./types.ts";
import { RANGE_LABEL, costValue, hitRate, sourceLabel, usageTotal } from "./types.ts";
import { formatRelativeTime } from "../format.ts";
import {
  formatBurnPerMin,
  formatCost,
  formatCount,
  formatMoney,
  formatRate,
  formatRemainingCN,
  formatShare,
  formatTokensCN,
  formatTokensShort,
  mainDelta,
} from "./format.ts";

/// —— 来源筛选 chips（原型：全部 + 各来源；主屏 title 带真实份额）——
export interface SourceChip {
  id: string;
  label: string;
  title: string;
  share: number | null;
}

export function sourceShare(snapshot: TokenSnapshot | null, source: string): number | null {
  if (source === "all") return 1;
  if (!snapshot) return null;
  const rows: TokenSourceRow[] = snapshot.sources ?? [];
  const total = rows.reduce((sum, row) => sum + usageTotal(row.totals.usage), 0);
  const row = rows.find((item) => item.source === source);
  return row && total > 0 ? usageTotal(row.totals.usage) / total : null;
}

export function sourceChips(snapshot: TokenSnapshot | null, current: string, withShare: boolean): SourceChip[] {
  const rows = snapshot?.sources ?? [];
  const rowsTotal = rows.reduce((sum, row) => sum + usageTotal(row.totals.usage), 0);
  const chips: SourceChip[] = [{ id: "all", label: "全部", title: "全部来源", share: rowsTotal > 0 ? 1 : null }];
  for (const row of rows) {
    const share = rowsTotal > 0 ? usageTotal(row.totals.usage) / rowsTotal : null;
    chips.push({
      id: row.source,
      label: row.label,
      title: withShare ? `${row.label} · 占 ${share == null ? "—" : `${Math.round(share * 100)}%`}` : row.label,
      share,
    });
  }
  if (current !== "all" && !chips.some((chip) => chip.id === current)) {
    const label = sourceLabel(current);
    chips.push({ id: current, label, title: withShare ? label : label, share: null });
  }
  return chips;
}

/// —— 数据源状态行（主屏 status / 分布屏 band）——
export interface StatusModel {
  short: string;
  full: string;
  distro: string;
  refreshedShort: string;
  refreshedDistro: string;
}

export function statusModel(status: TokenStatus | null, statusFailure: string | null, nowMs = Date.now()): StatusModel {
  const unavailable = (text: string): StatusModel => ({
    short: text,
    full: text,
    distro: text,
    refreshedShort: text,
    refreshedDistro: text,
  });
  if (statusFailure) return unavailable(`数据源状态不可用 · ${statusFailure}`);
  if (!status) return unavailable("数据源状态不可用 · —");
  if (!status.available) return unavailable(`数据源不可用 · ${status.error ?? "未知原因"}`);
  const indexed = formatCount(status.indexed_files);
  const total = formatCount(status.total_files);
  const events = formatCount(status.event_count);
  const relative = status.last_scan_ms ? formatRelativeTime(status.last_scan_ms / 1000, nowMs) : "—";
  if (status.indexing) {
    return unavailable(`索引中 · ${indexed} / ${total} 文件`);
  }
  return {
    short: `${indexed}/${total} 文件 · ${events} 事件 · ${relative}`,
    full: `已索引 ${indexed} / ${total} 文件 · ${events} 事件 · 上次扫描 ${relative}`,
    distro: `${indexed} 文件 · ${events} 事件 · ${relative}`,
    refreshedShort: `已刷新 · ${indexed}/${total} 文件 · ${events} 事件`,
    refreshedDistro: `已刷新 · ${indexed} / ${total} 文件 · ${events} 事件`,
  };
}

/// —— 主屏 hero / 四指标卡 / 缓存条 / 5h 窗口 ——
export interface HeroView {
  label: string;
  value: string;
  showUnit: boolean;
  deltaText: string;
  deltaTone: "up" | "down" | "none";
  sub: string;
}

export function heroView(snapshot: TokenSnapshot | null, range: TokenRange, currency: string): HeroView {
  const label = `总 Token · ${RANGE_LABEL[range]}`;
  if (!snapshot) {
    return { label, value: "—", showUnit: false, deltaText: "较上一周期 —", deltaTone: "none", sub: "成本 — · — 请求 · — 命中" };
  }
  const usage = snapshot.totals.usage;
  const total = usageTotal(usage);
  const previousTotal = usageTotal(snapshot.previous.usage);
  const hasData = total > 0 || snapshot.totals.requests > 0;
  const delta = mainDelta(total, previousTotal);
  return {
    label,
    value: hasData ? formatTokensCN(total) : "—",
    showUnit: hasData,
    deltaText: `较上一周期 ${delta.text}`,
    deltaTone: delta.tone,
    sub: `成本 ${formatMoney(costValue(snapshot.cost), currency)} · ${hasData ? formatCount(snapshot.totals.requests) : "—"} 请求 · ${formatRate(snapshot.cache_hit_rate)} 命中`,
  };
}

export type FamilyKey = "uncached" | "output" | "cache" | "requests";
export interface FamilyView {
  key: FamilyKey;
  label: string;
  value: string;
  share: string;
  color: string;
  spark: number[];
}

export function familyViews(snapshot: TokenSnapshot | null): FamilyView[] {
  const usage = snapshot?.totals.usage;
  const total = usageTotal(usage);
  const requests = snapshot?.totals.requests ?? 0;
  const hasData = total > 0 || requests > 0;
  const shareOf = (part: number) => (hasData && total > 0 ? `占 ${((part / total) * 100).toFixed(1)}%` : "占 —");
  const spark = snapshot?.sparklines;
  const valueOf = (part: number | undefined) => (hasData && part != null ? formatTokensCN(part) : "—");
  return [
    { key: "uncached", label: "未缓存输入", value: valueOf(usage?.uncached_in), share: shareOf(usage?.uncached_in ?? 0), color: "var(--accent)", spark: spark?.uncached_in ?? [] },
    { key: "output", label: "输出", value: valueOf(usage?.output), share: shareOf(usage?.output ?? 0), color: "var(--success-fill)", spark: spark?.output ?? [] },
    { key: "cache", label: "缓存读", value: valueOf(usage?.cache_read), share: shareOf(usage?.cache_read ?? 0), color: "var(--purple-fill)", spark: spark?.cache_read ?? [] },
    { key: "requests", label: "请求数", value: hasData ? formatCount(requests) : "—", share: "窗口内", color: "var(--warning-fill)", spark: spark?.requests ?? [] },
  ];
}

export interface CacheStripView {
  rate: string;
  ringDash: string;
  ringOffset: string;
  read: string;
  uncached: string;
  saved: string;
  title: string;
}

/// 缓存条圆环：r=12.4（原型 `ph-tk-cache .ring`）。
const CACHE_RING_C = 2 * Math.PI * 12.4;

export function cacheStripView(snapshot: TokenSnapshot | null, currency: string): CacheStripView {
  const usage = snapshot?.totals.usage;
  const total = usageTotal(usage);
  const hasData = total > 0 || (snapshot?.totals.requests ?? 0) > 0;
  const hit = snapshot?.cache_hit_rate ?? null;
  const hitPct = hit == null ? 0 : Math.max(0, Math.min(1, hit)) * 100;
  const rate = formatRate(hit);
  const cacheRead = usage?.cache_read ?? 0;
  const uncached = usage?.uncached_in ?? 0;
  const ratio = uncached > 0 ? `${(cacheRead / uncached).toFixed(1)}×` : "—";
  return {
    rate,
    ringDash: CACHE_RING_C.toFixed(1),
    ringOffset: (CACHE_RING_C * (1 - hitPct / 100)).toFixed(1),
    read: hasData ? formatTokensCN(cacheRead) : "—",
    uncached: hasData ? formatTokensCN(uncached) : "—",
    saved: formatMoney(snapshot?.cost?.cache_saved, currency),
    title: `命中率 ${rate} · 缓存读 / 未缓存 = ${ratio}`,
  };
}

export interface BlockHourView {
  label: string;
  short: string;
  height: string;
  empty: boolean;
  title: string;
}
export interface BlockView {
  label: string;
  remain: string;
  used: string;
  usedCost: string;
  burn: string;
  burnCost: string;
  predicted: string;
  predictedCost: string;
  hours: BlockHourView[];
}

export function blockView(block: TokenBlockReport | null | undefined, currency: string): BlockView {
  if (!block) {
    return { label: "—", remain: "—", used: "—", usedCost: "—", burn: "—", burnCost: "—", predicted: "—", predictedCost: "—", hours: [] };
  }
  const totals = usageTotal(block.totals.usage);
  const hasData = block.totals.requests > 0 || totals > 0;
  const max = Math.max(1, ...block.hours.map((hour) => (hour.usage ? usageTotal(hour.usage) : 0)));
  return {
    label: block.label || "—",
    remain: formatRemainingCN(block.remaining_ms),
    used: hasData ? formatTokensCN(totals) : "—",
    usedCost: formatMoney(block.totals.cost, currency),
    burn: formatBurnPerMin(block.burn_tokens_per_min),
    burnCost: block.burn_cost_per_hour == null ? "—" : `${formatMoney(block.burn_cost_per_hour, currency)}/h`,
    predicted: formatTokensCN(block.projected_tokens),
    predictedCost: formatMoney(block.projected_cost, currency),
    hours: block.hours.map((hour) => {
      const value = hour.usage ? usageTotal(hour.usage) : 0;
      const empty = !hour.usage;
      return {
        label: hour.label,
        short: hour.label.slice(0, 2),
        height: empty ? "2px" : `${Math.max(2, (value / max) * 11).toFixed(1)}px`,
        empty,
        title: `${hour.label} · ${hour.usage ? `${formatTokensCN(value)} tok` : "无数据"}`,
      };
    }),
  };
}

/// —— 主图（用量走势）：柱几何与坐标轴 ——
export function bucketLabel(label: string, range: TokenRange): string {
  /// 后端今日小时桶 label 为 `15`；原型统一展示 `15:00`（mock 已是 `15:00`，不重复加）。
  return range === "today" && /^[0-9]{2}$/.test(label) ? `${label}:00` : label;
}

export const SPARK_COLOR = {
  uncached: "var(--accent)",
  output: "var(--success-fill)",
  cache: "var(--purple-fill)",
  requests: "var(--warning-fill)",
} as const;

/// sparkline 路径：viewBox 0 0 70 26，x = i/(n-1)*70，y = 24 − 归一化*20（原型）。
export function sparkPath(values: number[]): string | null {
  if (!values.length) return null;
  const max = Math.max(...values);
  const min = Math.min(...values);
  const span = Math.max(1, max - min);
  const last = values.length - 1;
  return values
    .map((value, index) => {
      const x = last <= 0 ? 0 : (index / last) * 70;
      const y = 24 - ((value - min) / span) * 20;
      return `${index ? "L" : "M"}${x.toFixed(1)},${y.toFixed(1)}`;
    })
    .join(" ");
}

/// 主图横轴：今日固定 00–20 时 + 现在；7 / 30 天取桶 label 等间隔 + 现在（原型 axisFor）。
export function chartAxis(range: TokenRange, labels: string[]): string[] {
  if (range === "today") return ["00:00", "04:00", "08:00", "12:00", "16:00", "20:00", "现在"];
  const picks = range === "days7" ? [0, 1, 2, 3, 4, 5] : [0, 5, 10, 15, 20, 25];
  const axis = picks.filter((index) => index < labels.length).map((index) => labels[index]);
  axis.push("现在");
  return axis;
}

export type MainChartMode = "stacked" | "compare";
export type MainChartMetric = "tokens" | "requests";
export type MainChartPrimary = "current" | "previous";

export interface ChartPrimitive {
  key: string;
  x: string;
  y: string;
  width: string;
  height: string;
  fill?: string;
  rx?: string;
  opacity?: string;
  className?: string;
}
export interface MainBarModel {
  index: number;
  label: string;
  primitives: ChartPrimitive[];
  hitX: string;
  hitW: string;
  ariaLabel: string;
}
export interface MainChartInput {
  series: TokenBucket[];
  range: TokenRange;
  mode: MainChartMode;
  metric: MainChartMetric;
  primary: MainChartPrimary;
}

const MAIN_W = 392;
const MAIN_BASE = 70;
const MAIN_TOP = 4;

export function mainBarMax(series: TokenBucket[], metric: MainChartMetric): number {
  let max = 0;
  for (const bucket of series) {
    if (metric === "requests") max = Math.max(max, bucket.requests || 0);
    else max = Math.max(max, usageTotal(bucket.usage), usageTotal(bucket.previous));
  }
  return max > 0 ? max : 1;
}

function emptyColumn(x: number, width: number): ChartPrimitive {
  return { key: "empty", className: "empty-col", x: x.toFixed(1), y: "68", width: width.toFixed(1), height: "2", rx: "1" };
}

function mainStack(x: number, width: number, usage: TokenUsage | null, hOf: (value: number) => number): ChartPrimitive[] {
  if (!usage) return [];
  const total = usageTotal(usage);
  if (!total) return [];
  const height = hOf(total);
  const hc = Math.max(0.8, (height * usage.cache_read) / total);
  const ho = Math.max(0.8, (height * usage.output) / total);
  const hu = Math.max(0.8, (height * usage.uncached_in) / total);
  return [
    { key: "cache", x: x.toFixed(1), y: (MAIN_BASE - hc).toFixed(2), width: width.toFixed(1), height: hc.toFixed(2), fill: "var(--purple-fill)" },
    { key: "output", x: x.toFixed(1), y: (MAIN_BASE - hc - ho).toFixed(2), width: width.toFixed(1), height: ho.toFixed(2), fill: "var(--success-fill)" },
    { key: "uncached", x: x.toFixed(1), y: (MAIN_BASE - height).toFixed(2), width: width.toFixed(1), height: hu.toFixed(2), fill: "var(--accent)" },
  ];
}

/// 主图柱模型：逐桶给出 rect 图元与命中区（沿用原型 drawBars 的尺寸/比例算法，无来源缩放）。
export function buildMainBars(input: MainChartInput): MainBarModel[] {
  const { series, range, mode, metric, primary } = input;
  const count = series.length;
  if (!count) return [];
  const step = MAIN_W / count;
  const barW = Math.max(2, Math.min(18, step * 0.58));
  const hitW = Math.max(step, 28);
  const maxValue = mainBarMax(series, metric);
  const hOf = (value: number) => Math.max(2, (value / maxValue) * (MAIN_BASE - MAIN_TOP));
  return series.map((bucket, index) => {
    const x = index * step + (step - barW) / 2;
    const hitX = index * step + step / 2 - hitW / 2;
    const primitives: ChartPrimitive[] = [];
    if (metric === "requests") {
      if (!bucket.usage || !bucket.requests) primitives.push(emptyColumn(x, barW));
      else {
        const rh = hOf(bucket.requests);
        primitives.push({ key: "req", x: x.toFixed(1), y: (MAIN_BASE - rh).toFixed(1), width: barW.toFixed(1), height: rh.toFixed(1), fill: "var(--accent-solid)", rx: "1.5" });
      }
    } else if (mode === "compare") {
      const half = Math.max(1.5, barW / 2 - 0.5);
      if (!bucket.usage) primitives.push(emptyColumn(x, barW));
      else {
        primitives.push(...mainStack(x, half, bucket.usage, hOf));
        if (bucket.previous && usageTotal(bucket.previous) > 0) {
          const ph = hOf(usageTotal(bucket.previous));
          primitives.push({ key: "prev", x: (x + half + 1).toFixed(1), y: (MAIN_BASE - ph).toFixed(1), width: half.toFixed(1), height: ph.toFixed(1), fill: "var(--ink-3)", opacity: "0.45", rx: "1" });
        }
      }
    } else {
      const use = primary === "previous" ? bucket.previous : bucket.usage;
      if (!use) primitives.push(emptyColumn(x, barW));
      else primitives.push(...mainStack(x, barW, use, hOf));
    }
    const label = bucketLabel(bucket.label, range);
    const value = metric === "requests" ? (bucket.usage ? bucket.requests : null) : bucket.usage ? usageTotal(bucket.usage) : null;
    return {
      index,
      label,
      primitives,
      hitX: hitX.toFixed(1),
      hitW: hitW.toFixed(1),
      ariaLabel: `${label}${value == null ? " · 无会话" : ` · ${formatTokensCN(value)} tok`} · 打开单桶详情`,
    };
  });
}

/// —— 小时三段 / 天趋势 柱图模型（原型 HourlyDetail / TrendDetail 的 SVG 算法）——
export interface StackedSegment {
  key: string;
  x: string;
  y: string;
  width: string;
  height: string;
  fill: string;
}
export interface StackedBarView {
  index: number;
  label: string;
  cx: string;
  hitX: string;
  hitW: string;
  selected: boolean;
  empty: boolean;
  emptyRect: { x: string; y: string; width: string; height: string } | null;
  segments: StackedSegment[];
  showLabel: boolean;
  labelX: string;
  labelY: number;
}
export interface StackedBarsModel {
  width: number;
  svgHeight: number;
  hitHeight: number;
  tickX: number;
  rightX: number;
  top: number;
  plotHeight: number;
  gridY: string[];
  ticks: { y: string; text: string }[];
  bars: StackedBarView[];
  baseY: number;
}
export interface StackedBarsInput {
  series: TokenBucket[];
  range: TokenRange;
  width: number;
  selected: number;
  plotHeight: number;
  axisHeight: number;
  top: number;
  maxBarWidth: number;
  labelOffset: number;
}

const STACK_FAMILIES: { key: "cache_read" | "uncached_in" | "output"; fill: string }[] = [
  { key: "cache_read", fill: "var(--purple-fill)" },
  { key: "uncached_in", fill: "var(--blue)" },
  { key: "output", fill: "var(--green)" },
];
export const STACK_FAMILY_FILL = {
  cache_read: "var(--purple-fill)",
  uncached_in: "var(--blue)",
  output: "var(--green)",
} as const;

export function stackedBarsModel(input: StackedBarsInput): StackedBarsModel {
  const { series, range, selected, plotHeight, axisHeight, top, maxBarWidth, labelOffset } = input;
  const TICK_W = 36;
  const PAD_R = 4;
  const W = Math.max(260, Math.round(input.width || 392));
  const plotW = Math.max(40, W - TICK_W - 6);
  const count = series.length;
  const groupW = count > 0 ? plotW / count : plotW;
  const barW = Math.min(maxBarWidth, groupW * 0.6);
  let rawMax = 0;
  for (const bucket of series) rawMax = Math.max(rawMax, usageTotal(bucket.usage));
  const maxValue = rawMax > 0 ? rawMax : 1;
  const svgHeight = top + plotHeight + axisHeight;
  const gridY = [0.25, 0.5, 0.75, 1].map((ratio) => (top + plotHeight - ratio * plotHeight).toFixed(1));
  const ticks = [
    { y: (top + plotHeight + 4).toFixed(1), text: "0" },
    { y: (top + plotHeight - 0.5 * plotHeight + 4).toFixed(1), text: formatTokensShort(maxValue / 2) },
    { y: (top + plotHeight - plotHeight + 4).toFixed(1), text: formatTokensShort(maxValue) },
  ];
  const step = count > 20 ? 4 : count > 10 ? 2 : 1;
  const bars: StackedBarView[] = series.map((bucket, index) => {
    const cx = TICK_W + groupW * (index + 0.5);
    const on = index === selected;
    const segments: StackedSegment[] = [];
    let emptyRect: StackedBarView["emptyRect"] = null;
    if (!bucket.usage) {
      emptyRect = { x: (cx - barW / 2).toFixed(2), y: String(top + plotHeight - 3), width: barW.toFixed(2), height: "3" };
    } else {
      let cursor = top + plotHeight;
      for (const family of STACK_FAMILIES) {
        const value = bucket.usage[family.key] || 0;
        const height = (value / maxValue) * plotHeight;
        cursor -= height;
        if (height > 0.2) {
          segments.push({
            key: family.key,
            x: (cx - barW / 2).toFixed(2),
            y: cursor.toFixed(2),
            width: barW.toFixed(2),
            height: Math.max(0.7, height).toFixed(2),
            fill: family.fill,
          });
        }
      }
    }
    return {
      index,
      label: bucketLabel(bucket.label, range),
      cx: cx.toFixed(1),
      hitX: (TICK_W + groupW * index).toFixed(2),
      hitW: groupW.toFixed(2),
      selected: on,
      empty: !bucket.usage,
      emptyRect,
      segments,
      showLabel: index % step === 0,
      labelX: cx.toFixed(1),
      labelY: top + plotHeight + labelOffset,
    };
  });
  return {
    width: W,
    svgHeight,
    hitHeight: plotHeight + axisHeight,
    tickX: TICK_W,
    rightX: W - PAD_R,
    top,
    plotHeight,
    gridY,
    ticks,
    bars,
    baseY: top + plotHeight,
  };
}

/// —— 桶系列视图（小时三段 / 趋势 共用 snapshot.series）——
export interface SeriesView {
  index: number;
  label: string;
  usage: TokenUsage | null;
  requests: number;
  hit: number | null;
  total: number;
}

export function seriesViews(series: TokenBucket[], range: TokenRange): SeriesView[] {
  return series.map((bucket, index) => ({
    index,
    label: bucketLabel(bucket.label, range),
    usage: bucket.usage,
    requests: bucket.requests,
    hit: hitRate(bucket.usage),
    total: usageTotal(bucket.usage),
  }));
}

export function maxBucketTotal(series: TokenBucket[]): number {
  let max = 1;
  for (const bucket of series) max = Math.max(max, usageTotal(bucket.usage));
  return max;
}

/// —— 分布屏：行模型（行展开三段拆解）——
export const DISTRO_COLORS = [
  "var(--accent)",
  "var(--purple-fill)",
  "var(--success-fill)",
  "var(--warning-fill)",
  "var(--teal-fill)",
  "var(--danger-fill)",
  "var(--ink-2)",
  "var(--ink-3)",
];

export function distroColor(colorIndex: number): string {
  const span = DISTRO_COLORS.length;
  return DISTRO_COLORS[((colorIndex % span) + span) % span];
}

export interface DistroPartView {
  label: string;
  color: string;
  width: string;
  pct: string;
  value: string;
}
export interface DistroRowView {
  index: number;
  key: string;
  label: string;
  color: string;
  total: string;
  cost: string;
  share: string;
  sessions: string;
  requests: string;
  microWidth: string;
  expanded: boolean;
  dexId: string;
  parts: DistroPartView[];
}

export function distroRowViews(rows: TokenDistroRow[], currency: string, maxShare: number, expandedKey: string | null): DistroRowView[] {
  return rows.map((row, index) => {
    const color = distroColor(row.color_index);
    const rowTotal = usageTotal(row.usage);
    const parts: DistroPartView[] = [
      { label: "缓存读", color: "var(--purple-fill)", value: row.usage.cache_read },
      { label: "未缓存输入", color: "var(--blue)", value: row.usage.uncached_in },
      { label: "输出", color: "var(--green)", value: row.usage.output },
    ].map((part) => {
      const share = rowTotal > 0 ? part.value / rowTotal : null;
      return {
        label: part.label,
        color: part.color,
        width: `${share == null ? 0 : Math.max(1, share * 100).toFixed(1)}%`,
        pct: formatShare(share),
        value: formatTokensShort(part.value),
      };
    });
    return {
      index,
      key: row.key,
      label: row.label,
      color,
      total: formatTokensShort(rowTotal),
      cost: formatCost(row.cost, currency),
      share: formatShare(row.share),
      sessions: formatCount(row.sessions),
      requests: formatCount(row.requests),
      microWidth: `${Math.max(2, maxShare > 0 ? (row.share / maxShare) * 100 : 0).toFixed(1)}%`,
      expanded: expandedKey === row.key,
      dexId: `tk-dex-${index}`,
      parts,
    };
  });
}
