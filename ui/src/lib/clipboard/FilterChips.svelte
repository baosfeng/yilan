<script lang="ts">
  import type { ClipCollection, ClipFilter, ClipSource, ClipTag } from "./types";
  import { sourceChipLabel, sourceFilterValue, sourceLabel } from "./source";

  let {
    value,
    count,
    onchange,
    sources = [],
    source = null,
    onsource,
    /// 标签筛选（M12.5）：null = 不过滤；传入标签名（大小写不敏感）。
    tags = [],
    tag = null,
    ontag,
    /// 集合筛选（M12.5）：null = 不过滤；传入集合 id。
    collections = [],
    collection = null,
    oncollection,
  }: {
    value: ClipFilter;
    count: number;
    onchange: (next: ClipFilter) => void;
    sources?: ClipSource[];
    source?: string | null;
    onsource?: (next: string | null) => void;
    tags?: ClipTag[];
    tag?: string | null;
    ontag?: (next: string | null) => void;
    collections?: ClipCollection[];
    collection?: number | null;
    oncollection?: (next: number | null) => void;
  } = $props();

  /// 与契约对齐：all/text/image/file；「收藏」走 `pinned=true` 后端过滤（M12.5 起不在前端筛）。
  const CHIPS: { id: ClipFilter; label: string }[] = [
    { id: "all", label: "全部" },
    { id: "text", label: "文本" },
    { id: "image", label: "图片" },
    { id: "file", label: "文件" },
    { id: "pinned", label: "收藏" },
  ];

  let open = $state<"source" | "tag" | "collection" | null>(null);

  /// 当前选中的来源文案：拿不到来源就显示「—」，不隐藏整块。
  const activeLabel = $derived(sourceChipLabel(source, sources));
  const tagLabel = $derived(tag ? `标签：${tag}` : "标签");
  const collectionLabel = $derived.by(() => {
    if (collection === null) return "集合";
    const hit = collections.find((entry) => entry.id === collection);
    return `集合：${hit ? hit.name : `#${collection}`}`;
  });

  function pickSource(next: string | null): void {
    open = null;
    onsource?.(next);
  }

  function pickTag(next: string | null): void {
    open = null;
    ontag?.(next);
  }

  function pickCollection(next: number | null): void {
    open = null;
    oncollection?.(next);
  }
</script>

<div class="chips" role="tablist" aria-label="剪贴板类型过滤">
  {#each CHIPS as chip (chip.id)}
    <button
      type="button"
      class="chip"
      class:active={value === chip.id}
      role="tab"
      aria-selected={value === chip.id}
      onclick={() => onchange(chip.id)}
    >{chip.label}</button>
  {/each}

  {#if sources.length > 0}
    <div class="source-wrap">
      <button
        type="button"
        class="chip source"
        class:active={!!source}
        aria-haspopup="menu"
        aria-expanded={open === "source"}
        title="按来源 App 过滤"
        onclick={() => (open = open === "source" ? null : "source")}
      >{activeLabel}
        <svg viewBox="0 0 8 8" aria-hidden="true"><path d="M1.4 3 4 5.6 6.6 3" fill="none" stroke="currentColor" stroke-width="1.1" stroke-linecap="round" /></svg>
      </button>
      {#if open === "source"}
        <div class="mask" role="presentation" onclick={() => (open = null)}></div>
        <div class="menu" role="menu" aria-label="来源 App">
          <button type="button" role="menuitemradio" aria-checked={!source} class:picked={!source} onclick={() => pickSource(null)}>全部来源</button>
          {#each sources as entry (sourceFilterValue(entry))}
            <button
              type="button"
              role="menuitemradio"
              aria-checked={source === sourceFilterValue(entry)}
              class:picked={source === sourceFilterValue(entry)}
              onclick={() => pickSource(sourceFilterValue(entry))}
            >
              <span class="name">{sourceLabel(entry)}</span>
              <span class="n">{entry.count}</span>
            </button>
          {/each}
        </div>
      {/if}
    </div>
  {/if}

  {#if tags.length > 0}
    <div class="source-wrap">
      <button
        type="button"
        class="chip source"
        class:active={!!tag}
        aria-haspopup="menu"
        aria-expanded={open === "tag"}
        title="按标签过滤"
        data-testid="filter-tags"
        onclick={() => (open = open === "tag" ? null : "tag")}
      >{tagLabel}
        <svg viewBox="0 0 8 8" aria-hidden="true"><path d="M1.4 3 4 5.6 6.6 3" fill="none" stroke="currentColor" stroke-width="1.1" stroke-linecap="round" /></svg>
      </button>
      {#if open === "tag"}
        <div class="mask" role="presentation" onclick={() => (open = null)}></div>
        <div class="menu" role="menu" aria-label="标签" data-testid="filter-tags-menu">
          <button type="button" role="menuitemradio" aria-checked={!tag} class:picked={!tag} onclick={() => pickTag(null)}>全部标签</button>
          {#each tags as entry (entry.name)}
            <button
              type="button"
              role="menuitemradio"
              aria-checked={tag?.toLowerCase() === entry.name.toLowerCase()}
              class:picked={tag?.toLowerCase() === entry.name.toLowerCase()}
              onclick={() => pickTag(entry.name)}
            >
              <span class="name">#{entry.name}</span>
              <span class="n">{entry.count}</span>
            </button>
          {/each}
        </div>
      {/if}
    </div>
  {/if}

  {#if collections.length > 0}
    <div class="source-wrap">
      <button
        type="button"
        class="chip source"
        class:active={collection !== null}
        aria-haspopup="menu"
        aria-expanded={open === "collection"}
        title="按集合过滤"
        data-testid="filter-collections"
        onclick={() => (open = open === "collection" ? null : "collection")}
      >{collectionLabel}
        <svg viewBox="0 0 8 8" aria-hidden="true"><path d="M1.4 3 4 5.6 6.6 3" fill="none" stroke="currentColor" stroke-width="1.1" stroke-linecap="round" /></svg>
      </button>
      {#if open === "collection"}
        <div class="mask" role="presentation" onclick={() => (open = null)}></div>
        <div class="menu" role="menu" aria-label="集合" data-testid="filter-collections-menu">
          <button type="button" role="menuitemradio" aria-checked={collection === null} class:picked={collection === null} onclick={() => pickCollection(null)}>全部集合</button>
          {#each collections as entry (entry.id)}
            <button
              type="button"
              role="menuitemradio"
              aria-checked={collection === entry.id}
              class:picked={collection === entry.id}
              onclick={() => pickCollection(entry.id)}
            >
              <span class="name">◇ {entry.name}</span>
              <span class="n">{entry.count}</span>
            </button>
          {/each}
        </div>
      {/if}
    </div>
  {/if}

  <span class="hits">{count} 条</span>
</div>

<style>
  .chips {
    position: relative; flex: 0 0 auto; display: flex; align-items: center; gap: 5px;
    padding: 0 14px 6px;
  }
  .chip {
    appearance: none; border: 1px solid var(--line); background: var(--card); color: var(--ink-2);
    font: inherit; font-size: 11px; line-height: 16px; padding: 2px 9px; border-radius: 999px;
    cursor: pointer; white-space: nowrap;
    transition: color 0.12s ease, border-color 0.12s ease, background 0.12s ease;
  }
  .chip:hover { border-color: color-mix(in srgb, var(--blue) 30%, var(--line)); color: var(--ink); }
  .chip.active {
    border-color: color-mix(in srgb, var(--blue) 45%, var(--line));
    background: color-mix(in srgb, var(--blue) 8%, var(--card)); color: var(--blue); font-weight: 600;
  }
  .chip:focus-visible { outline: 2px solid color-mix(in srgb, var(--blue) 55%, transparent); outline-offset: 1px; }
  .source-wrap { position: relative; display: inline-flex; }
  .chip.source { display: inline-flex; align-items: center; gap: 3px; max-width: 92px; overflow: hidden; text-overflow: ellipsis; }
  .chip.source svg { width: 8px; height: 8px; display: block; flex: 0 0 auto; }
  .mask { position: fixed; inset: 0; z-index: 16; }
  .menu {
    position: absolute; top: 22px; left: 0; z-index: 17; min-width: 156px; max-height: 232px;
    overflow-y: auto; padding: 4px; border: 1px solid var(--line); border-radius: 9px;
    background: var(--card); box-shadow: 0 10px 26px rgba(15, 23, 42, 0.18);
  }
  .menu button {
    display: flex; align-items: center; gap: 8px; width: 100%; padding: 4px 7px; border: 0;
    border-radius: 6px; background: transparent; color: var(--ink); font: inherit; font-size: 11.5px;
    text-align: left; cursor: pointer;
  }
  .menu button:hover { background: color-mix(in srgb, var(--blue) 8%, var(--card)); color: var(--blue); }
  .menu button.picked { color: var(--blue); font-weight: 600; }
  .menu .name { flex: 1 1 auto; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .menu .n { flex: 0 0 auto; font-size: 10px; color: var(--ink-3); font-variant-numeric: tabular-nums; }
  .hits { margin-left: auto; font-size: 10px; color: var(--ink-3); font-variant-numeric: tabular-nums; white-space: nowrap; }
</style>
