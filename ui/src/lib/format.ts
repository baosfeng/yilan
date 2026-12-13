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
