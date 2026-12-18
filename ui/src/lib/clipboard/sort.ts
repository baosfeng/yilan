/// 剪贴板 mock 排序（M12.5 / M12.7 / M16.2 · G3 / M16.4 · G13），与后端 store::order_by 同口径。
/// 收藏（置顶）组按 pinTo 排最前（top）或最后（bottom）；组内：
/// lastCopiedAt 保留手动 sort_order（NULL 在后）→ created_at 倒序；其余按模式 + created_at 倒序。
import type { ClipItem, ClipPinTo, ClipSortMode } from "./types";

export function sorted(items: ClipItem[], sort: ClipSortMode = "lastCopiedAt", pinTo: ClipPinTo = "top"): ClipItem[] {
  return [...items].sort((a, b) => {
    if (a.is_pinned !== b.is_pinned) return (a.is_pinned ? 1 : -1) * (pinTo === "top" ? -1 : 1);
    if (sort === "firstCopiedAt") return a.created_at - b.created_at || a.id.localeCompare(b.id);
    if (sort === "numberOfCopies") return b.copy_count - a.copy_count || b.created_at - a.created_at || a.id.localeCompare(b.id);
    const aOrder = a.sort_order;
    const bOrder = b.sort_order;
    if ((aOrder === null) !== (bOrder === null)) return aOrder === null ? 1 : -1;
    if (aOrder !== null && bOrder !== null && aOrder !== bOrder) return aOrder - bOrder;
    return b.created_at - a.created_at;
  });
}
