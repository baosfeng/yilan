/// 额度数值格式：口径来自 docs/12-M5契约.md「数值原值展示，不四舍五入」。
/// 百分比最多 2 位小数去尾零（49.058667 → 49.06%）；金额/credits 不补尾零；
/// 拿不到的值为 null → 「—」，绝不渲染成 0。
import type { UsageTotals, WindowView } from "./types";

function trimFixed(value: number, digits: number): string {
  const fixed = value.toFixed(digits);
  return fixed.includes(".") ? fixed.replace(/\.?0+$/, "") : fixed;
}

/// 0..1 → 百分比文字；null/NaN → 「—」。
export function formatQuotaPercent(remaining: number | null | undefined): string {
  if (remaining == null || !Number.isFinite(remaining)) return "—";
  const pct = Math.min(1, Math.max(0, remaining)) * 100;
  return `${trimFixed(pct, 2)}%`;
}

/// 进度条填充百分比（0..100）；不可得不填充。
export function barWidth(remaining: number | null | undefined): string {
  if (remaining == null || !Number.isFinite(remaining)) return "0%";
  return `${Math.min(1, Math.max(0, remaining)) * 100}%`;
}

/// 金额原值：USD `$`、CNY `¥`、其它 `110.00 CHF`。千分位，不补尾零。
export function formatAmount(value: number | null | undefined, currency = "USD"): string {
  if (value == null || !Number.isFinite(value)) return "—";
  const abs = Math.abs(value);
  // 货币金额统一两位小数（¥86.42 / ¥12.30），避免同一列出现 12.3 与 86.42 两种精度。
  const text = abs.toLocaleString("en-US", { minimumFractionDigits: 2, maximumFractionDigits: 2 });
  const sign = value < 0 ? "-" : "";
  if (currency === "USD") return `${sign}$${text}`;
  if (currency === "CNY") return `${sign}¥${text}`;
  return `${sign}${text} ${currency}`;
}

/// credits / 数值：千分位，原值。
export function formatAmountValue(value: number | null | undefined): string {
  if (value == null || !Number.isFinite(value)) return "—";
  return value.toLocaleString("en-US", { minimumFractionDigits: 0, maximumFractionDigits: 6 });
}

/// 窗口的「已用 / 限额」行；单位缺失或不可得返回空串（整行不渲染）。
export function windowUsageText(w: WindowView): string {
  if (w.used == null || w.limit == null) return "";
  if (w.unit === "currency") {
    return `已用 ${formatAmount(w.used)} / ${formatAmount(w.limit)}`;
  }
  if (w.unit === "credits") {
    return `已用 ${formatAmountValue(w.used)} / ${formatAmountValue(w.limit)}`;
  }
  return `已用 ${formatAmountValue(w.used)} / ${formatAmountValue(w.limit)}`;
}

/// 时钟：HH:MM。
export function formatClock(ms: number): string {
  const d = new Date(ms);
  return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
}

/// 重置时刻：当天只给 HH:MM，跨天给 M/D HH:MM（面板窄，省字符）。
export function formatResetAt(ms: number | null | undefined, nowMs = Date.now()): string {
  if (ms == null || !Number.isFinite(ms)) return "—";
  const d = new Date(ms);
  const n = new Date(nowMs);
  const sameDay = d.getFullYear() === n.getFullYear() && d.getMonth() === n.getMonth() && d.getDate() === n.getDate();
  const clock = formatClock(ms);
  return sameDay ? clock : `${d.getMonth() + 1}/${d.getDate()} ${clock}`;
}

/// 卡内重置整行（M21 原型口径：相对倒计时）：`2 小时 41 分后重置` / `3 天 7 小时后重置` / `18 天后重置`。
/// 无重置时间 → 「无重置周期」；已到 / 已过重置时间 → 「即将重置」。
export function resetLine(ms: number | null | undefined, nowMs = Date.now()): string {
  if (ms == null || !Number.isFinite(ms)) return "无重置周期";
  if (ms <= nowMs) return "即将重置";
  const total = Math.max(1, Math.ceil((ms - nowMs) / 60000));
  const days = Math.floor(total / 1440);
  const hours = Math.floor((total % 1440) / 60);
  const minutes = total % 60;
  if (days > 0) return `${days} 天${hours > 0 ? ` ${hours} 小时` : ""}后重置`;
  if (hours > 0) return `${hours} 小时${minutes > 0 ? ` ${minutes} 分` : ""}后重置`;
  return `${minutes} 分后重置`;
}

/// 计数：千分位整数。
export function formatCount(value: number | null | undefined): string {
  if (value == null || !Number.isFinite(value)) return "—";
  return Math.round(value).toLocaleString("en-US");
}

/// token 数化简（摘要行用）：1.3 亿 / 128.4 万，去尾零。
export function formatTokensShort(value: number | null | undefined): string {
  if (value == null || !Number.isFinite(value)) return "—";
  if (value >= 1e8) return `${trimFixed(value / 1e8, 1)} 亿`;
  if (value >= 1e4) return `${trimFixed(value / 1e4, 1)} 万`;
  return formatCount(value);
}

/// 收起态摘要行（仅 supports_usage）：`1,842 次 · 入 128.4 万`。
export function usageSummary(totals: UsageTotals | null | undefined): string {
  if (!totals) return "—";
  return `${formatCount(totals.request_count)} 次 · 入 ${formatTokensShort(totals.input_tokens)}`;
}

/// 距重置还剩几天（余额型「本周期剩余 N 天」）。
export function daysUntil(ms: number | null | undefined, nowMs = Date.now()): number | null {
  if (ms == null || !Number.isFinite(ms)) return null;
  return Math.max(0, Math.ceil((ms - nowMs) / 86400000));
}

/// 紧凑 token 数（用量趋势读数用，K/M/B/T，与原型 fmtShort 同口径）。
export function formatTokensCompact(value: number | null | undefined): string {
  if (value == null || !Number.isFinite(value)) return "—";
  const units = ["", "K", "M", "B", "T"];
  let n = Math.abs(value);
  let u = 0;
  while (n >= 1000 && u < units.length - 1) {
    n /= 1000;
    u += 1;
  }
  const sign = value < 0 ? "-" : "";
  if (u === 0) return sign + Math.round(n).toLocaleString("en-US");
  if (n >= 100) return sign + n.toFixed(0) + units[u];
  if (n >= 10) return sign + n.toFixed(1) + units[u];
  return sign + n.toFixed(2) + units[u];
}

/// 用量金额（趋势详情用）：≥1 两位小数，<1 四位小数；null → 「—」。
export function formatUsd(value: number | null | undefined): string {
  if (value == null || !Number.isFinite(value)) return "—";
  const abs = Math.abs(value);
  return `${value < 0 ? "-" : ""}$${abs.toFixed(abs >= 1 ? 2 : 4)}`;
}
