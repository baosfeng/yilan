/// 来源筛选口径（M12.3）：前端三个调用点共用一份，避免哨兵值散落。
import type { ClipItem, ClipSource } from "./types";

/// 「空来源」哨兵：与后端 `UNKNOWN_SOURCE` 同值。
export const UNKNOWN_SOURCE = "__none__";

/// 传给筛选命令的值：有 bundle id 用它，否则归到空来源。
export function sourceFilterValue(entry: ClipSource): string {
  return entry.bundle_id?.trim() || UNKNOWN_SOURCE;
}

/// 下拉里显示的文案：有名字用名字，没名字用 bundle id，都没有就是「—」。
export function sourceLabel(entry: ClipSource): string {
  const name = entry.app_name?.trim();
  if (name) return name;
  const bundle = entry.bundle_id?.trim();
  return bundle || "—";
}

/// chip 上的当前筛选文案：不过滤时只说「来源」。
export function sourceChipLabel(
  source: string | null,
  sources: ClipSource[],
): string {
  if (!source) return "来源";
  if (source === UNKNOWN_SOURCE) return "来源：—";
  const hit = sources.find((entry) => sourceFilterValue(entry) === source);
  return `来源：${hit ? sourceLabel(hit) : source}`;
}

/// 条目是否命中当前来源筛选（null = 不过滤）。
export function matchesSource(
  item: Pick<ClipItem, "source_bundle_id">,
  source: string | null,
): boolean {
  if (!source) return true;
  const bundle = item.source_bundle_id?.trim() || "";
  return source === UNKNOWN_SOURCE ? bundle === "" : bundle === source;
}
