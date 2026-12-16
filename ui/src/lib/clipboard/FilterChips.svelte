<script lang="ts">
  import type { ClipFilter, ClipSource } from "./types";
  import { sourceChipLabel, sourceFilterValue, sourceLabel } from "./source";

  let {
    value,
    count,
    onchange,
    sources = [],
    source = null,
    onsource,
  }: {
    value: ClipFilter;
    count: number;
    onchange: (next: ClipFilter) => void;
    /// 最近来源（M12.3）：条数 + 名字，按最后一次出现时间倒序。
    sources?: ClipSource[];
    /// 当前来源筛选：null = 不过滤；`__none__` = 只看空来源。
    source?: string | null;
    onsource?: (next: string | null) => void;
  } = $props();

  /// 与契约对齐：all/text/image/file；收藏是前端在结果上的附加过滤。
  const CHIPS: { id: ClipFilter; label: string }[] = [
    { id: "all", label: "全部" },
    { id: "text", label: "文本" },
    { id: "image", label: "图片" },
    { id: "file", label: "文件" },
    { id: "pinned", label: "收藏" },
  ];

  let open = $state(false);

  /// 当前选中的来源文案：拿不到来源就显示「—」，不隐藏整块。
  const activeLabel = $derived(sourceChipLabel(source, sources));

  function pick(next: string | null): void {
    open = false;
    onsource?.(next);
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
        aria-expanded={open}
        title="按来源 App 过滤"
        onclick={() => (open = !open)}
      >{activeLabel}
        <svg viewBox="0 0 8 8" aria-hidden="true"><path d="M1.4 3 4 5.6 6.6 3" fill="none" stroke="currentColor" stroke-width="1.1" stroke-linecap="round" /></svg>
      </button>
      {#if open}
        <div class="mask" role="presentation" onclick={() => (open = false)}></div>
        <div class="menu" role="menu" aria-label="来源 App">
          <button
            type="button"
            role="menuitemradio"
            aria-checked={!source}
            class:picked={!source}
            onclick={() => pick(null)}
          >全部来源</button>
          {#each sources as entry (sourceFilterValue(entry))}
            <button
              type="button"
              role="menuitemradio"
              aria-checked={source === sourceFilterValue(entry)}
              class:picked={source === sourceFilterValue(entry)}
              onclick={() => pick(sourceFilterValue(entry))}
            >
              <span class="name">{sourceLabel(entry)}</span>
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
    position: relative;
    flex: 0 0 auto;
    display: flex;
    align-items: center;
    gap: 5px;
    padding: 0 14px 6px;
  }

  .chip {
    appearance: none;
    border: 1px solid var(--line);
    background: var(--card);
    color: var(--ink-2);
    font: inherit;
    font-size: 11px;
    line-height: 16px;
    padding: 2px 9px;
    border-radius: 999px;
    cursor: pointer;
    transition: color 0.12s ease, border-color 0.12s ease, background 0.12s ease;
  }

  .chip:hover { border-color: color-mix(in srgb, var(--blue) 30%, var(--line)); color: var(--ink); }

  .chip.active {
    border-color: color-mix(in srgb, var(--blue) 45%, var(--line));
    background: color-mix(in srgb, var(--blue) 8%, var(--card));
    color: var(--blue);
    font-weight: 600;
  }

  .chip:focus-visible {
    outline: 2px solid color-mix(in srgb, var(--blue) 55%, transparent);
    outline-offset: 1px;
  }

  .source-wrap { position: relative; display: inline-flex; }

  .chip.source { display: inline-flex; align-items: center; gap: 3px; }

  .chip.source svg { width: 8px; height: 8px; display: block; }

  .mask { position: fixed; inset: 0; z-index: 16; }

  .menu {
    position: absolute;
    top: 22px;
    left: 0;
    z-index: 17;
    min-width: 156px;
    max-height: 232px;
    overflow-y: auto;
    padding: 4px;
    border: 1px solid var(--line);
    border-radius: 9px;
    background: var(--card);
    box-shadow: 0 10px 26px rgba(15, 23, 42, 0.18);
  }

  .menu button {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    padding: 4px 7px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--ink);
    font: inherit;
    font-size: 11.5px;
    text-align: left;
    cursor: pointer;
  }

  .menu button:hover {
    background: color-mix(in srgb, var(--blue) 8%, var(--card));
    color: var(--blue);
  }

  .menu button.picked { color: var(--blue); font-weight: 600; }

  .menu .name {
    flex: 1 1 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .menu .n {
    flex: 0 0 auto;
    font-size: 10px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }

  .hits {
    margin-left: auto;
    font-size: 10px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
</style>
