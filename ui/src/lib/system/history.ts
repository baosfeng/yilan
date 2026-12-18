// 系统指标 / 传感器历史曲线的纯逻辑（M13.9 / M16.4）：Null 语义可单测，组件只负责绘制。
import type { SensorHistory } from "./api";

/// 历史曲线的最小点形状：只需时间戳；序列值按 key 读取（数字 / null / 缺失都允许）。
export type HistoryRow = { ts_ms: number };

/// 取一个有限数值；null / 缺失 / 非有限值返回 null（不当作 0）。
export function historyValue<T extends HistoryRow>(point: T, key: keyof T & string): number | null {
  const value = point[key];
  return typeof value === "number" && Number.isFinite(value) ? value : null;
}

/// 最近一个有效值（跳过尾部 null）；整段没有有效值时返回 null，由 UI 显示「—」。
export function latestValue<T extends HistoryRow>(points: T[], key: keyof T & string): number | null {
  for (let i = points.length - 1; i >= 0; i--) {
    const value = historyValue(points[i], key);
    if (value !== null) return value;
  }
  return null;
}

/// 数值序列 → SVG path 段。null / 缺失 / 非有限值处断线（新开一段），不连到 0，也不补点。
/// `top` 是绘图区上沿（默认等于 pad，保持旧行为）；传更大的值可在顶部给纵轴标签留出空白带，
/// 峰值（ratio = 1）停在 top 处而不与标签相压。
export function historySegments<T extends HistoryRow>(
  points: T[],
  key: keyof T & string,
  yMax: number,
  width: number,
  height: number,
  pad: number,
  top: number = pad,
): string[] {
  const segments: string[] = [];
  let current: string[] = [];
  const count = points.length;
  for (let i = 0; i < count; i++) {
    const value = historyValue(points[i], key);
    if (value === null) {
      if (current.length > 0) {
        segments.push(current.join(" "));
        current = [];
      }
      continue;
    }
    const x = count <= 1 ? 0 : (i / (count - 1)) * width;
    const ratio = Math.min(1, Math.max(0, value / yMax));
    const y = height - pad - ratio * (height - pad - top);
    current.push((current.length === 0 ? "M" : "L") + x.toFixed(2) + "," + y.toFixed(2));
  }
  if (current.length > 0) segments.push(current.join(" "));
  return segments;
}

/// 把 per-series 传感器历史（`system_sensor_history`）合并成按 ts 的宽行：同一拍的多条序列落到一行，
/// 缺失序列 / 非有限值不补点（读出来是 null → 断线），时间按升序。
export function sensorHistoryRows(
  history: SensorHistory,
): Array<{ ts_ms: number } & Record<string, number | null>> {
  const rows = new Map<number, { ts_ms: number } & Record<string, number | null>>();
  for (const item of history.series) {
    for (const point of item.points) {
      if (!Number.isFinite(point.value)) continue;
      const row = rows.get(point.ts_ms) ?? { ts_ms: point.ts_ms };
      row[item.key] = point.value;
      rows.set(point.ts_ms, row);
    }
  }
  return [...rows.values()].sort((a, b) => a.ts_ms - b.ts_ms);
}
