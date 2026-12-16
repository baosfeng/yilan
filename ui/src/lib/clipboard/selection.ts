/// 多选态纯逻辑（M12.7）：页面只存一个 `Set<string>`，增删改都由这里算。
export function toggleSelected(current: ReadonlySet<string>, id: string): Set<string> {
  const next = new Set(current);
  if (next.has(id)) next.delete(id);
  else next.add(id);
  return next;
}

export function selectAll(ids: string[]): Set<string> {
  return new Set(ids);
}

/// 列表刷新后丢弃已不可见的选中项（删除 / 过滤掉的不再计入已选条数）。
export function pruneSelection(current: ReadonlySet<string>, visible: string[]): Set<string> {
  const keep = new Set(visible);
  const next = new Set<string>();
  for (const id of current) {
    if (keep.has(id)) next.add(id);
  }
  return next;
}
