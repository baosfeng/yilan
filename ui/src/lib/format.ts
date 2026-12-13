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
