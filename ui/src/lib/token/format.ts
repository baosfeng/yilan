/// Token 页数值格式：token 数带千分位，大数按 K/M/B 化简（十进制，三位有效）。
/// 不引其它模块：这一层是纯函数，`node --test src/lib/token/format.test.ts` 直接跑（Node 26 原生 TS）。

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
  return `${Math.round(rate * 100)}%`;
}

export interface DeltaView {
  text: string;
  tone: "up" | "down" | "flat" | "none";
}

/// 相对上一周期变化。上一周期只有零头时会算出五位数百分比（真机踩过 `↑ 725195.0%`），
/// 所以按四档走：
/// - 非有限 / 两边都 0 → 「—」（tone none，不假装有变化）；
/// - 上一周期 0、本周期 > 0 → 「新增」（tone up）；
/// - 上一周期 > 0：放大 ≥ 10 倍改给倍率（`↑ 7252×`），其余给百分比；
/// - 与上一周期差值 < 0.05% → 「持平」。
export function deltaText(current: number, previous: number): DeltaView {
  if (!Number.isFinite(current) || !Number.isFinite(previous)) {
    return { text: "—", tone: "none" };
  }
  if (previous <= 0) {
    return current > 0 ? { text: "新增", tone: "up" } : { text: "—", tone: "none" };
  }
  const ratio = (current - previous) / previous;
  if (ratio >= 9) return { text: `↑ ${(current / previous).toFixed(0)}×`, tone: "up" };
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

/// 金额：USD `$`、CNY `¥`、其它 `12.34 CHF`（与额度页 `billing/format.ts` 同一符号约定）。
/// 块级成本常只有几分钱，按量级自动加位数，避免全都显示成 $0.00。
export function formatCost(value: number | null | undefined, currency = "USD"): string {
  if (value == null || !Number.isFinite(value)) return "—";
  const abs = Math.abs(value);
  const digits = abs >= 1 ? 2 : abs >= 0.01 ? 3 : 4;
  const text = abs.toFixed(digits);
  const sign = value < 0 ? "-" : "";
  const code = (currency || "USD").toUpperCase();
  if (code === "USD") return `${sign}$${text}`;
  if (code === "CNY") return `${sign}¥${text}`;
  return `${sign}${text} ${code}`;
}

/// 每小时金额（burn rate 用）：`$0.24/h`。
export function formatCostRate(value: number | null | undefined, currency = "USD"): string {
  if (value == null || !Number.isFinite(value)) return "—";
  return `${formatCost(value, currency)}/h`;
}

/// token 速率：按 K/M 化简，单位由调用方在文案里带。
export function formatRatePerMin(value: number | null | undefined): string {
  if (value == null || !Number.isFinite(value)) return "—";
  return formatTokensShort(value);
}

/// 剩余时长：`3h12m` / `42m`；≤0 或缺失 → 「—」。
export function formatDuration(ms: number | null | undefined): string {
  if (ms == null || !Number.isFinite(ms) || ms <= 0) return "—";
  const minutes = Math.floor(ms / 60_000);
  const hours = Math.floor(minutes / 60);
  const rest = minutes % 60;
  if (hours > 0) return `${hours}h${String(rest).padStart(2, "0")}m`;
  return `${minutes}m`;
}

/// 中文大数（主屏）：≥1e8 → `2.65 亿`，≥1e4 → `331 万`，其余整数；缺失 → 「—」。
export function formatTokensCN(value: number | null | undefined): string {
  if (value == null || !Number.isFinite(value)) return "—";
  const abs = Math.abs(value);
  const sign = value < 0 ? "-" : "";
  if (abs >= 1e8) return `${sign}${(abs / 1e8).toFixed(2).replace(/\.?0+$/, "")} 亿`;
  if (abs >= 1e4) return `${sign}${Math.round(abs / 1e4).toLocaleString("en-US")} 万`;
  return `${sign}${Math.round(abs)}`;
}

/// 主屏金额（两位小数，原型 `$4.31`）；缺失 → 「—」；币种非 USD 用对应符号。
export function formatMoney(value: number | null | undefined, currency = "USD"): string {
  if (value == null || !Number.isFinite(value)) return "—";
  const code = (currency || "USD").toUpperCase();
  if (code === "USD") return `$${value.toFixed(2)}`;
  if (code === "CNY") return `¥${value.toFixed(2)}`;
  return `${value.toFixed(2)} ${code}`;
}

/// 主屏 burn（原型 `15.3 万/min`）；缺失 → 「—」。
export function formatBurnPerMin(value: number | null | undefined): string {
  if (value == null || !Number.isFinite(value)) return "—";
  return `${(value / 1e4).toFixed(1)} 万/min`;
}

/// 5h 窗口剩余（原型 `2 小时 22 分`）；缺失 / 非正 → 「—」。
export function formatRemainingCN(ms: number | null | undefined): string {
  if (ms == null || !Number.isFinite(ms) || ms <= 0) return "—";
  const totalMinutes = Math.floor(ms / 60_000);
  const hours = Math.floor(totalMinutes / 60);
  const minutes = totalMinutes % 60;
  if (hours > 0) return minutes > 0 ? `${hours} 小时 ${minutes} 分` : `${hours} 小时`;
  return `${minutes} 分`;
}

export interface MainDelta {
  text: string;
  tone: "up" | "down" | "none";
}

/// 主屏「较上一周期」口径：上一周期为 0 / 非有限 → 「—」；±0.05% 内持平；否则箭头 + 一位小数。
export function mainDelta(current: number, previous: number): MainDelta {
  if (!Number.isFinite(current) || !Number.isFinite(previous) || previous <= 0) {
    return { text: "—", tone: "none" };
  }
  const pct = ((current - previous) / previous) * 100;
  if (Math.abs(pct) < 0.05) return { text: "持平", tone: "none" };
  return { text: `${pct > 0 ? "↑" : "↓"} ${Math.abs(pct).toFixed(1)}%`, tone: pct > 0 ? "up" : "down" };
}
