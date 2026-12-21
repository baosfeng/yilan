/// 用量图表纯逻辑：柱高归一化 / 空态判定 / 坐标轴标签（node 单测可直接加载）。
import type { UsageBucket, UsageView } from "./types";
import { formatClock } from "./format.ts";

export const USAGE_CHART_WIDTH = 100;
export const USAGE_CHART_HEIGHT = 46;

export interface UsageBar {
  x: number;
  y: number;
  width: number;
  height: number;
  last: boolean;
}

export interface UsageBars {
  bars: (UsageBar | null)[];
  hasData: boolean;
}

/// 柱高按桶请求数归一化；缺失 / 非正数的桶返回 null（不画 2px 假柱）。
export function usageBars(buckets: UsageBucket[]): UsageBars {
  const values = buckets.map((bucket) => {
    const value = bucket.metrics?.request_count;
    return value != null && Number.isFinite(value) && value > 0 ? value : null;
  });
  let max = 0;
  for (const value of values) if (value != null) max = Math.max(max, value);
  const slot = values.length > 0 ? USAGE_CHART_WIDTH / values.length : USAGE_CHART_WIDTH;
  const width = Math.max(1.2, slot * 0.62);
  const bars = values.map((value, index) => {
    if (value == null || max <= 0) return null;
    const height = Math.max(2, (value / max) * (USAGE_CHART_HEIGHT - 4));
    return {
      x: index * slot + (slot - width) / 2,
      y: USAGE_CHART_HEIGHT - height,
      width,
      height,
      last: index === values.length - 1,
    };
  });
  return { bars, hasData: bars.some((bar) => bar != null) };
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
