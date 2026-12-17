/// 面板页签顺序纯逻辑（无 DOM 依赖，node --test 直接可测）。
/// 规则见 docs/m15-gap/general.md §3.2：设置里的已知 id 按设置顺序在前（去重），
/// 未列出的默认页按默认顺序追加，未知 id 忽略 —— 任何页签都不会因遗漏 id 而消失。

export interface PanelTabDef {
  id: string;
  label: string;
}

export function resolvePanelTabs<T extends PanelTabDef>(saved: readonly unknown[] | null | undefined, defaults: readonly T[]): T[] {
  const byId = new Map(defaults.map((tab) => [tab.id, tab]));
  const seen = new Set<string>();
  const ordered: T[] = [];
  for (const raw of saved ?? []) {
    if (typeof raw !== "string") continue;
    const id = raw.trim();
    const tab = byId.get(id);
    if (!tab || seen.has(id)) continue;
    seen.add(id);
    ordered.push(tab);
  }
  for (const tab of defaults) {
    if (!seen.has(tab.id)) ordered.push(tab);
  }
  return ordered;
}

/// 按生效顺序把 id 上移（delta=-1）或下移（delta=1），返回完整六页顺序；越界/未知 id 原样返回。
export function movePanelTab<T extends PanelTabDef>(saved: readonly string[] | null | undefined, defaults: readonly T[], id: string, delta: -1 | 1): string[] {
  const ids = resolvePanelTabs(saved, defaults).map((tab) => tab.id);
  const index = ids.indexOf(id);
  const target = index + delta;
  if (index < 0 || target < 0 || target >= ids.length) return ids;
  [ids[index], ids[target]] = [ids[target], ids[index]];
  return ids;
}
