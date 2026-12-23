/// 用量趋势纯逻辑：时间轴映射 / 单调三次插值密集采样 / 空态判定 / 坐标轴标签（node 单测可直接加载）。
import type { UsageBucket, UsageView } from "./types";
import { formatClock } from "./format.ts";

export const USAGE_CHART_WIDTH = 360;
export const USAGE_CHART_HEIGHT = 64;
/// 每个相邻真实桶之间再细分 8 段：360px 宽下约 1.5–2px 一个绘制点。
export const USAGE_SPLINE_STEPS = 8;

const INSET_X = 3;
const INSET_TOP = 6;
const INSET_BOTTOM = 5;
/// 基线 y：让最后一点的圆点/光晕完整落在 64px 绘图区内。
export const USAGE_BASELINE_Y = USAGE_CHART_HEIGHT - INSET_BOTTOM;

export interface UsagePoint {
  /// 原始桶下标，悬浮命中用
  index: number;
  value: number;
  x: number;
  y: number;
  from_ms: number;
  until_ms: number;
}

export interface UsageCurve {
  /// 有值的真实桶（request_count 有限且 >= 0）；悬浮读数只认这些点
  points: UsagePoint[];
  /// 连续段折线路径：null / 非法值断线，不跨缺口连线
  lines: string[];
  /// 与 lines 一一对应的闭合面积路径
  areas: string[];
  /// 被缺口隔开的孤立单点：没有线段可画时仍要可见
  dots: UsagePoint[];
  hasData: boolean;
  max: number;
  /// 最后一个有值的真实桶（末点高亮）
  last: UsagePoint | null;
}

function valueOf(bucket: UsageBucket): number | null {
  const value = bucket.metrics?.request_count;
  return value != null && Number.isFinite(value) && value >= 0 ? value : null;
}

function round2(value: number): number {
  return Math.round(value * 100) / 100;
}

/// 以首末桶中点为两端锚点，按真实时间差分铺满绘图区：折线首末点对齐两侧轴标签，
/// 中间各点仍按桶中点的时间差定位（不是等距假时间轴）。
function xPositions(buckets: UsageBucket[], width: number): number[] {
  const plot = Math.max(1, width - INSET_X * 2);
  const timed =
    buckets.length > 0 &&
    buckets.every((bucket) => bucket.until_ms > bucket.from_ms) &&
    (buckets[buckets.length - 1].from_ms + buckets[buckets.length - 1].until_ms) / 2 >
      (buckets[0].from_ms + buckets[0].until_ms) / 2;
  if (timed) {
    const first = (buckets[0].from_ms + buckets[0].until_ms) / 2;
    const last = (buckets[buckets.length - 1].from_ms + buckets[buckets.length - 1].until_ms) / 2;
    return buckets.map((bucket) => INSET_X + (((bucket.from_ms + bucket.until_ms) / 2 - first) / (last - first)) * plot);
  }
  const count = buckets.length;
  if (count <= 1) return buckets.map(() => INSET_X + plot / 2);
  return buckets.map((_, index) => INSET_X + (index / (count - 1)) * plot);
}

interface Sample {
  x: number;
  y: number;
}

/// Fritsch–Carlson 单调三次 Hermite：切线取加权调和平均，不过冲（不把 0 拉成负值、
/// 不把峰值抬过真实最大值），再按 USAGE_SPLINE_STEPS 细分采样成折线路径。
function denseSegment(segment: Sample[], top: number, base: number): { line: string; area: string } {
  const n = segment.length;
  const h: number[] = [];
  const slope: number[] = [];
  for (let i = 0; i < n - 1; i += 1) {
    const dx = segment[i + 1].x - segment[i].x;
    h.push(dx);
    slope.push(dx > 0 ? (segment[i + 1].y - segment[i].y) / dx : 0);
  }
  const tangent: number[] = new Array(n).fill(0);
  if (n === 2) {
    tangent[0] = slope[0];
    tangent[1] = slope[0];
  } else {
    tangent[0] = slope[0];
    tangent[n - 1] = slope[n - 2];
    for (let i = 1; i < n - 1; i += 1) {
      if (slope[i - 1] === 0 || slope[i] === 0 || slope[i - 1] * slope[i] < 0) {
        tangent[i] = 0;
      } else {
        const w1 = 2 * h[i] + h[i - 1];
        const w2 = h[i] + 2 * h[i - 1];
        tangent[i] = (w1 + w2) / (w1 / slope[i - 1] + w2 / slope[i]);
      }
    }
  }
  const samples: Sample[] = [];
  for (let i = 0; i < n - 1; i += 1) {
    const step = h[i] > 0 ? USAGE_SPLINE_STEPS : 1;
    const started = i === 0 ? 0 : 1;
    for (let k = started; k <= step; k += 1) {
      const t = k / step;
      const t2 = t * t;
      const t3 = t2 * t;
      const dx = h[i];
      const y =
        (2 * t3 - 3 * t2 + 1) * segment[i].y +
        (t3 - 2 * t2 + t) * dx * tangent[i] +
        (-2 * t3 + 3 * t2) * segment[i + 1].y +
        (t3 - t2) * dx * tangent[i + 1];
      samples.push({ x: segment[i].x + t * dx, y: Math.min(base, Math.max(top, y)) });
    }
  }
  const line = samples.map((point, index) => `${index === 0 ? "M" : "L"}${round2(point.x)} ${round2(point.y)}`).join(" ");
  const area = [
    `M${round2(samples[0].x)} ${base}`,
    ...samples.map((point) => `L${round2(point.x)} ${round2(point.y)}`),
    `L${round2(samples[samples.length - 1].x)} ${base}`,
    "Z",
  ].join(" ");
  return { line, area };
}

/// 真实桶 → 绘制曲线。0 是有效基线点；null / 负数 / 非有限值断线；全 0 或全空 → hasData=false。
export function usageCurve(buckets: UsageBucket[], width = USAGE_CHART_WIDTH, height = USAGE_CHART_HEIGHT): UsageCurve {
  const plotWidth = width > 0 ? width : USAGE_CHART_WIDTH;
  const plotHeight = height > 0 ? height : USAGE_CHART_HEIGHT;
  const base = plotHeight - INSET_BOTTOM;
  const xs = xPositions(buckets, plotWidth);
  const raw: (UsagePoint | null)[] = buckets.map((bucket, index) => {
    const value = valueOf(bucket);
    return value == null
      ? null
      : { index, value, x: xs[index], y: 0, from_ms: bucket.from_ms, until_ms: bucket.until_ms };
  });
  let max = 0;
  for (const point of raw) if (point) max = Math.max(max, point.value);
  if (max <= 0) {
    return { points: [], lines: [], areas: [], dots: [], hasData: false, max: 0, last: null };
  }
  const top = INSET_TOP;
  const points: UsagePoint[] = [];
  for (const point of raw) {
    if (!point) continue;
    point.y = base - (point.value / max) * (base - top);
    points.push(point);
  }
  const lines: string[] = [];
  const areas: string[] = [];
  const dots: UsagePoint[] = [];
  let start = 0;
  while (start < raw.length) {
    if (!raw[start]) {
      start += 1;
      continue;
    }
    let end = start;
    while (end + 1 < raw.length && raw[end + 1]) end += 1;
    const run = raw.slice(start, end + 1).filter((point): point is UsagePoint => point != null);
    if (run.length === 1) {
      dots.push(run[0]);
    } else {
      const dense = denseSegment(run.map((point) => ({ x: point.x, y: point.y })), top, base);
      lines.push(dense.line);
      areas.push(dense.area);
    }
    start = end + 1;
  }
  return { points, lines, areas, dots, hasData: true, max, last: points[points.length - 1] ?? null };
}

/// 坐标轴：day 用 M/D；hour 同一天用 HH:mm，跨天时起点补 M/D（终点只给 HH:mm）。
export function usageAxis(usage: Pick<UsageView, "granularity" | "from_ms" | "until_ms">): { from: string; to: string } {
  const start = new Date(usage.from_ms);
  const end = new Date(usage.until_ms);
  const date = (value: Date) => `${value.getMonth() + 1}/${value.getDate()}`;
  if (usage.granularity === "day") return { from: date(start), to: date(end) };
  const clock = (value: Date) => formatClock(value.getTime());
  const crossesDay =
    start.getFullYear() !== end.getFullYear() || start.getMonth() !== end.getMonth() || start.getDate() !== end.getDate();
  return { from: crossesDay ? `${date(start)} ${clock(start)}` : clock(start), to: clock(end) };
}

/// 悬浮读数的桶时间：day 给 M/D；hour 给 HH:mm–HH:mm（跨天起点补 M/D）。
export function usageBucketLabel(
  bucket: Pick<UsageBucket, "from_ms" | "until_ms">,
  granularity: UsageView["granularity"],
): string {
  const from = new Date(bucket.from_ms);
  const until = new Date(bucket.until_ms);
  const date = (value: Date) => `${value.getMonth() + 1}/${value.getDate()}`;
  if (granularity === "day") return date(from);
  const crossesDay =
    from.getFullYear() !== until.getFullYear() || from.getMonth() !== until.getMonth() || from.getDate() !== until.getDate();
  const start = crossesDay ? `${date(from)} ${formatClock(bucket.from_ms)}` : formatClock(bucket.from_ms);
  return `${start}–${formatClock(bucket.until_ms)}`;
}

/// 峰值桶下标（只认 finite 且 >= 0 的真实桶值）；全 0 / 全空返回 null。
export function usagePeakIndex(buckets: UsageBucket[]): number | null {
  let max = 0;
  for (const bucket of buckets) {
    const value = bucket.metrics?.request_count;
    if (value != null && Number.isFinite(value) && value >= 0) max = Math.max(max, value);
  }
  if (max <= 0) return null;
  const index = buckets.findIndex((bucket) => bucket.metrics?.request_count === max);
  return index >= 0 ? index : null;
}
