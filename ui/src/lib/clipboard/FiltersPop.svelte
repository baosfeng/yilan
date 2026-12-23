<script lang="ts">
  import type { ClipCollection, ClipSource, ClipTag } from "./types";
  import { sourceLabel } from "./source";
  import type { PopupSort, TypeFilter } from "./popup";

  let {
    typeFilter,
    favOnly,
    sourceFilter,
    tagFilter,
    collectionFilter,
    sortMode,
    sources,
    tags,
    collections,
    shownCount = 0,
    onType,
    onSource,
    onTag,
    onCollection,
    onSort,
    onFavOnly,
    onReset,
    onClose,
    aid = () => undefined,
  }: {
    typeFilter: TypeFilter;
    favOnly: boolean;
    sourceFilter: string | null;
    tagFilter: string | null;
    collectionFilter: number | null;
    sortMode: PopupSort;
    sources: ClipSource[];
    tags: ClipTag[];
    collections: ClipCollection[];
    shownCount?: number;
    onType: (value: TypeFilter) => void;
    onSource: (value: string | null) => void;
    onTag: (value: string | null) => void;
    onCollection: (value: number | null) => void;
    onSort: (value: PopupSort) => void;
    onFavOnly: (value: boolean) => void;
    onReset: () => void;
    onClose: () => void;
    aid?: (name: string) => string | undefined;
  } = $props();

  const TYPES: { id: TypeFilter; label: string }[] = [
    { id: "all", label: "全部" },
    { id: "text", label: "文本" },
    { id: "link", label: "链接" },
    { id: "image", label: "图片" },
    { id: "file", label: "文件" },
  ];
  const SORTS: { id: PopupSort; label: string }[] = [
    { id: "recent", label: "最近" },
    { id: "first", label: "首次复制" },
    { id: "copies", label: "复制次数" },
  ];

  function sourceId(entry: ClipSource): string {
    return entry.bundle_id?.trim() || "__none__";
  }

  const applied = $derived.by(() => {
    const out: { key: string; label: string; clear: () => void }[] = [];
    if (typeFilter !== "all") out.push({ key: "type", label: `类型：${TYPES.find((item) => item.id === typeFilter)?.label ?? typeFilter}`, clear: () => onType("all") });
    if (favOnly) out.push({ key: "fav", label: "只看收藏", clear: () => onFavOnly(false) });
    if (sourceFilter) {
      const hit = sources.find((entry) => sourceId(entry) === sourceFilter);
      out.push({ key: "source", label: `来源：${hit ? sourceLabel(hit) : "—"}`, clear: () => onSource(null) });
    }
    if (tagFilter) out.push({ key: "tag", label: `#${tagFilter}`, clear: () => onTag(null) });
    if (collectionFilter !== null) {
      const hit = collections.find((entry) => entry.id === collectionFilter);
      out.push({ key: "coll", label: `集合：${hit?.name ?? "—"}`, clear: () => onCollection(null) });
    }
    return out;
  });
</script>

<div class="clip-pop clip-pop--filters" role="dialog" aria-label="筛选与排序" data-od-id={aid("pop")}>
  <div class="clip-pop-head" data-od-id={aid("pop-head")}>
    <div><h2 class="clip-pop-title">筛选与排序</h2><p class="clip-pop-sub">条件可叠加；点已选条件移除，Esc 清空筛选与搜索</p></div>
    <button type="button" class="clip-pop-close" aria-label="关闭筛选" onclick={onClose}>×</button>
  </div>
  <div class="clip-pop-body" data-od-id={aid("pop-body")}>
    <div class="clip-fgroup"><span class="clip-fgroup-title">类型</span><div class="clip-fchips">
      {#each TYPES as option (option.id)}
        <button type="button" class="clip-fchip" class:is-on={typeFilter === option.id} aria-pressed={typeFilter === option.id} onclick={() => onType(option.id)}>{option.label}</button>
      {/each}
    </div></div>
    <div class="clip-fgroup"><span class="clip-fgroup-title">来源</span><div class="clip-fchips">
      <button type="button" class="clip-fchip" class:is-on={sourceFilter === null} aria-pressed={sourceFilter === null} onclick={() => onSource(null)}>全部</button>
      {#each sources as entry (sourceId(entry))}
        <button type="button" class="clip-fchip" class:is-on={sourceFilter === sourceId(entry)} aria-pressed={sourceFilter === sourceId(entry)} onclick={() => onSource(sourceFilter === sourceId(entry) ? null : sourceId(entry))}>{sourceLabel(entry)} <span class="n">{entry.count}</span></button>
      {/each}
    </div></div>
    <div class="clip-fgroup"><span class="clip-fgroup-title">标签</span><div class="clip-fchips">
      <button type="button" class="clip-fchip" class:is-on={tagFilter === null} aria-pressed={tagFilter === null} onclick={() => onTag(null)}>全部</button>
      {#each tags as tag (tag.name)}
        <button type="button" class="clip-fchip" class:is-on={tagFilter === tag.name} aria-pressed={tagFilter === tag.name} onclick={() => onTag(tagFilter === tag.name ? null : tag.name)}>#{tag.name} <span class="n">{tag.count}</span></button>
      {/each}
    </div></div>
    <div class="clip-fgroup"><span class="clip-fgroup-title">集合</span><div class="clip-fchips">
      <button type="button" class="clip-fchip" class:is-on={collectionFilter === null} aria-pressed={collectionFilter === null} onclick={() => onCollection(null)}>全部</button>
      {#each collections as collection (collection.id)}
        <button type="button" class="clip-fchip" class:is-on={collectionFilter === collection.id} aria-pressed={collectionFilter === collection.id} onclick={() => onCollection(collectionFilter === collection.id ? null : collection.id)}>{collection.name} <span class="n">{collection.count}</span></button>
      {/each}
    </div></div>
    <div class="clip-fgroup"><span class="clip-fgroup-title">排序</span><div class="clip-fchips">
      {#each SORTS as option (option.id)}
        <button type="button" class="clip-fchip" class:is-on={sortMode === option.id} aria-pressed={sortMode === option.id} onclick={() => onSort(option.id)}>{option.label}</button>
      {/each}
    </div></div>
    <div class="clip-fapplied" role="group" aria-label="已选条件">
      <span class="lbl">已选</span>
      {#if applied.length === 0}
        <span>无 · 显示全部 {shownCount} 条</span>
      {:else}
        {#each applied as condition (condition.key)}
          <button type="button" class="clip-fcond" title="移除这个条件" onclick={condition.clear}>{condition.label}<span class="x">×</span></button>
        {/each}
      {/if}
    </div>
  </div>
  <div class="clip-pop-foot" data-od-id={aid("pop-foot")}>
    <button type="button" class="clip-btn clip-btn--sm" onclick={onReset}>重置</button><span class="clip-spring"></span>
    <button type="button" class="clip-btn clip-btn--sm clip-btn--primary" onclick={onClose}>完成</button>
  </div>
</div>
