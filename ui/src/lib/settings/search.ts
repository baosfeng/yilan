/// 设置项搜索（纯函数：显式传索引，见 search.test.ts）。标题命中优先，同义词命中其次，分类名命中最后。
import type { SettingItem } from "./catalog";

export interface SearchHit extends SettingItem {
  sectionLabel: string;
  /// 0 = 标题命中，1 = 同义词命中，2 = 只有分类名命中。
  rank: number;
}

export function searchSettings(items: SettingItem[], query: string, limit = 10): SearchHit[] {
  const needle = query.trim().toLowerCase();
  if (!needle) return [];
  const hits: SearchHit[] = [];
  for (const item of items) {
    const label = item.label.toLowerCase();
    let rank = -1;
    if (label.includes(needle)) rank = label.startsWith(needle) ? 0 : 1;
    else if (item.keywords.some((word) => word.toLowerCase().includes(needle))) rank = 1;
    else if (item.sectionLabel.toLowerCase().includes(needle)) rank = 2;
    if (rank < 0) continue;
    hits.push({ ...item, rank });
  }
  hits.sort((a, b) => a.rank - b.rank);
  return hits.slice(0, limit);
}

/// 命中项所在的唯一分类集合：搜索结果按页分组时用。
export function hitSections(hits: SearchHit[]): string[] {
  return [...new Set(hits.map((hit) => hit.section))];
}
