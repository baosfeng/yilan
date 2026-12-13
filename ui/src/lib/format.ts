const UNITS = ["B", "K", "M", "G", "T"];

/// 与 Rust 侧 format_bytes_short 同口径：十进制、三位有效数字。
export function formatBytesShort(bytes: number): string {
  let value = bytes;
  let unit = 0;
  while (value >= 1000 && unit < UNITS.length - 1) {
    value /= 1000;
    unit += 1;
  }
  if (unit === 0) return `${Math.round(value)} ${UNITS[unit]}`;
  if (value >= 100) return `${value.toFixed(0)} ${UNITS[unit]}`;
  if (value >= 10) return `${value.toFixed(1)} ${UNITS[unit]}`;
  return `${value.toFixed(2)} ${UNITS[unit]}`;
}

export function formatPercent(ratio: number): string {
  return `${Math.round(ratio * 100)}%`;
}

/// 速率：数值口径复用 formatBytesShort，单位补全为 B/s（流量卡仍用 G/M，两者互不影响）。
/// 例：9.29 M → 9.29 MB/s；512 B → 512 B/s。
export function formatRate(bytesPerSecond: number): string {
  const text = formatBytesShort(bytesPerSecond);
  return text.endsWith(" B") ? `${text}/s` : `${text}B/s`;
}

/// Wi-Fi 协商速率：≥100 Mbps 取整，否则保留一位小数。
export function formatMbps(mbps: number): string {
  return `${mbps >= 100 ? Math.round(mbps) : mbps.toFixed(1)} Mbps`;
}

/// 温度：整数摄氏度。
export function formatTemp(celsius: number): string {
  return `${Math.round(celsius)}°C`;
}

/// 剪贴板相对时间：一分钟内「刚刚」，超过 30 天退回日期。
export function formatRelativeTime(unixSeconds: number, nowMs = Date.now()): string {
  const diff = Math.max(0, nowMs / 1000 - unixSeconds);
  if (diff < 60) return "刚刚";
  if (diff < 3600) return `${Math.floor(diff / 60)} 分钟前`;
  if (diff < 86400) return `${Math.floor(diff / 3600)} 小时前`;
  const days = Math.floor(diff / 86400);
  if (days === 1) return "昨天";
  if (days < 30) return `${days} 天前`;
  return new Date(unixSeconds * 1000).toLocaleDateString("zh-CN");
}

/// 功耗：一位小数瓦。
export function formatPower(watt: number): string {
  return `${watt.toFixed(1)} W`;
}

/// IOPS：千位以内取整，过千折算 K。
export function formatIops(iops: number): string {
  if (iops >= 10000) return `${(iops / 1000).toFixed(0)}K`;
  if (iops >= 1000) return `${(iops / 1000).toFixed(1)}K`;
  return `${Math.round(iops)}`;
}

/// 负载：两位小数，与 uptime / top 同口径。
export function formatLoad(value: number): string {
  return value.toFixed(2);
}

/// 折线路径：默认按序列自身最大值归一化；传 scaleTo 时多条线共用同一上限（读/写可比）。
/// 不足两点不出线。
export function sparklinePath(values: number[], w: number, h: number, scaleTo?: number): string {
  if (values.length < 2) return "";
  let hi = scaleTo ?? 0;
  for (const value of values) hi = Math.max(hi, value);
  if (hi <= 0) hi = 1;
  return values
    .map((value, i) => {
      const x = (i / (values.length - 1)) * w;
      const y = h - Math.min(1, Math.max(0, value / hi)) * (h - 2) - 1;
      return `${i === 0 ? "M" : "L"}${x.toFixed(2)},${y.toFixed(2)}`;
    })
    .join(" ");
}
