/// Token 页数值格式：token 数带千分位，大数按 K/M/B 化简（十进制，三位有效）。
/// 百分比口径复用 ui/src/lib/format.ts 的 formatPercent。
import { formatPercent } from "../format";

const UNITS = ["", "K", "M", "B", "T"];

/// 全量 token 数：千分位。
export function formatTokens(value: number | null | undefined): string {
  if (value == null || !Number.isFinite(value)) return "—";
  return Math.round(value).toLocaleString("en-US");
}

/// 化简档位（K/M/B/T）：三位有效数字，整数不带小数点。
export function formatTokensShort(value: number | null | undefined): string {
  if (value == null || !Number.isFinite(value)) return "—";
  let n = Math.abs(value);
  let unit = 0;
  while (n >= 1000 && unit < UNITS.length - 1) {
    n /= 1000;
    unit += 1;
  }
  const sign = value < 0 ? "-" : "";
  if (unit === 0) return `${sign}${Math.round(n)}`;
  if (n >= 100) return `${sign}${n.toFixed(0)}${UNITS[unit]}`;
  if (n >= 10) return `${sign}${n.toFixed(1)}${UNITS[unit]}`;
  return `${sign}${n.toFixed(2)}${UNITS[unit]}`;
}

/// 请求数：整数千分位。
export function formatCount(value: number | null | undefined): string {
  if (value == null || !Number.isFinite(value)) return "—";
  return Math.round(value).toLocaleString("en-US");
}

/// 0..1 占比：一位小数；分母缺失为 null 时「—」。
export function formatShare(ratio: number | null | undefined): string {
  if (ratio == null || !Number.isFinite(ratio)) return "—";
  return `${(ratio * 100).toFixed(1)}%`;
}

/// 命中率：一位小数，null → 「—」（绝不显示 0%）。
export function formatRate(rate: number | null | undefined): string {
  if (rate == null || !Number.isFinite(rate)) return "—";
  return `${(rate * 100).toFixed(1)}%`;
}

/// 整数百分比：给环 / 大字用。
export function formatRateWhole(rate: number | null | undefined): string {
  if (rate == null || !Number.isFinite(rate)) return "—";
  return formatPercent(rate);
}

export interface DeltaView {
  text: string;
  tone: "up" | "down" | "flat" | "none";
}

/// 相对上一周期变化：基数为 0 / 缺失时 tone=none、文案「—」。
export function deltaText(current: number, previous: number): DeltaView {
  if (!Number.isFinite(current) || !Number.isFinite(previous) || previous <= 0) {
    return { text: "—", tone: "none" };
  }
  const ratio = (current - previous) / previous;
  if (Math.abs(ratio) < 0.0005) return { text: "持平", tone: "flat" };
  const arrow = ratio > 0 ? "↑" : "↓";
  return { text: `${arrow} ${Math.abs(ratio * 100).toFixed(1)}%`, tone: ratio > 0 ? "up" : "down" };
}

/// 时间：面板内只用时:分，避免长日期撑破行。
export function formatClock(ms: number): string {
  const d = new Date(ms);
  return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
}

/// 日期：MM-DD。
export function formatMonthDay(ms: number): string {
  const d = new Date(ms);
  return `${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}
