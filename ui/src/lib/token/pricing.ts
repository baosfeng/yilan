/// 定价快照展示的纯函数：来源 → 中文标签、抓取时间本地格式化（缺失一律「—」）。

/// 当前后端 `PriceTable::source()` 只发 embedded / cache；pinned / override 为查表口径保留映射。
const PRICING_SOURCE_LABEL: Record<string, string> = {
  embedded: "内嵌快照",
  cache: "联网缓存",
  pinned: "本机钉值",
  override: "用户覆盖",
};

export function pricingSourceLabel(source: string | null | undefined): string {
  if (!source) return "—";
  return PRICING_SOURCE_LABEL[source] ?? "—";
}

function pad(value: number): string {
  return String(value).padStart(2, "0");
}

function validDate(ms: number | null | undefined): Date | null {
  if (ms == null || !Number.isFinite(ms) || ms <= 0) return null;
  const date = new Date(ms);
  return Number.isNaN(date.getTime()) ? null : date;
}

/// 本地时区 `YYYY-MM-DD HH:mm`；缺失 / 非法 → 「—」（不显示 0 或当前时间）。
export function formatPricingTime(ms: number | null | undefined): string {
  const date = validDate(ms);
  if (!date) return "—";
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(date.getHours())}:${pad(date.getMinutes())}`;
}

/// 本地时区 `YYYY-MM-DD`；缺失 / 非法 → 「—」。
export function formatPricingDay(ms: number | null | undefined): string {
  const date = validDate(ms);
  if (!date) return "—";
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
}
