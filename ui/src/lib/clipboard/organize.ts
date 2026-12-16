/// 标签 / 拖拽排序的 UI 纯逻辑（M12.5 / M12.7）：与 core `organize.rs` 同口径。
import type { ClipFilter } from "./types";

export const TAG_MAX_CHARS = 24;

function collapseLimited(raw: string, maxChars: number): string {
  const chars: string[] = [];
  let pendingSpace = false;
  for (const ch of raw.trim()) {
    if (/\s/.test(ch)) {
      if (chars.length > 0) pendingSpace = true;
      continue;
    }
    if (pendingSpace) {
      if (chars.length >= maxChars) break;
      chars.push(" ");
      pendingSpace = false;
    }
    if (chars.length >= maxChars) break;
    chars.push(ch);
  }
  return chars.join("");
}

/// 去首尾空白、去前导 `#`、压缩空白、最多 24 字符。
export function normalizeTag(raw: string): string {
  return collapseLimited(raw.trim().replace(/^#+/, "").trim(), TAG_MAX_CHARS);
}

/// 输入框里用逗号 / 顿号 / 换行分隔多个标签：归一 + 大小写不敏感去重。
export function parseTags(raw: string): string[] {
  const seen = new Set<string>();
  const out: string[] = [];
  for (const part of raw.split(/[,，、\n]/)) {
    const tag = normalizeTag(part);
    if (!tag) continue;
    const key = tag.toLowerCase();
    if (seen.has(key)) continue;
    seen.add(key);
    out.push(tag);
  }
  return out;
}

/// 拖拽移动：把 from 位置的 id 移到 to（越界原样返回）。
export function moveItem(ids: string[], from: number, to: number): string[] {
  const out = [...ids];
  if (from < 0 || from >= out.length) return out;
  const target = Math.min(Math.max(0, to), out.length - 1);
  if (from === target) return out;
  const [id] = out.splice(from, 1);
  out.splice(target, 0, id);
  return out;
}

export interface ReorderContext {
  filter: ClipFilter;
  query: string;
  source: string | null;
  tag: string | null;
  collection: number | null;
  selecting: boolean;
}

/// 只在「全部」+ 无搜索 + 无来源 / 标签 / 集合筛选 + 非多选时允许拖拽排序。
export function canReorder(ctx: ReorderContext): boolean {
  return (
    ctx.filter === "all" &&
    ctx.query.trim() === "" &&
    ctx.source === null &&
    ctx.tag === null &&
    ctx.collection === null &&
    !ctx.selecting
  );
}
