<script lang="ts">
  /// 搜索框：按设置项名称过滤（纯逻辑在 search.ts），命中后跳到对应分类并高亮该行。
  import { ITEMS } from "./catalog";
  import { searchSettings, type SearchHit } from "./search";
  import type { SectionId } from "./types";

  let {
    onselect,
  }: { onselect: (section: SectionId, key: string) => void } = $props();

  let query = $state("");
  let open = $state(false);
  let active = $state(0);
  let input: HTMLInputElement | undefined = $state();

  const hits = $derived(searchSettings(ITEMS, query, 8));
  const visible = $derived(open && query.trim().length > 0);

  function pick(hit: SearchHit) {
    onselect(hit.section, hit.key ?? "");
    query = "";
    open = false;
    input?.blur();
  }

  function move(delta: number) {
    if (hits.length === 0) return;
    active = (active + delta + hits.length) % hits.length;
  }

  function clear() {
    query = "";
    open = false;
    input?.focus();
  }

  /// 设置窗快捷键入口（契约 C13）：⌘F 聚焦并选中现有搜索词；Esc 清空搜索（不抢焦点）；无内容时由设置窗关窗。
  export function focusSearch() {
    input?.focus();
    input?.select();
  }

  export function clearQuery() {
    query = "";
    open = false;
  }

  export function hasContent(): boolean {
    return query.length > 0;
  }
</script>

<div class="search-wrap">
  <form
    class="search"
    role="search"
    onsubmit={(event) => {
      event.preventDefault();
      if (hits[active]) pick(hits[active]);
    }}
  >
    <span class="magnify" aria-hidden="true">
      <svg width="12" height="12" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.4">
        <circle cx="5" cy="5" r="3.4" /><line x1="7.6" y1="7.6" x2="10.4" y2="10.4" />
      </svg>
    </span>
    <input
      bind:this={input}
      bind:value={query}
      type="text"
      placeholder="搜索设置项…"
      aria-label="搜索设置项"
      spellcheck="false"
      oninput={() => {
        open = true;
        active = 0;
      }}
      onfocus={() => (open = true)}
      onblur={() => setTimeout(() => (open = false), 120)}
      onkeydown={(event) => {
        if (event.key === "ArrowDown") {
          event.preventDefault();
          move(1);
        } else if (event.key === "ArrowUp") {
          event.preventDefault();
          move(-1);
        } else if (event.key === "Escape") {
          // 空搜索不拦截：让 Esc 冒泡到设置窗去关窗（先清空搜索、再关窗）。
          if (query.length === 0) return;
          event.preventDefault();
          event.stopPropagation();
          clear();
        }
      }}
    />
    {#if query}
      <button type="button" class="clear" aria-label="清空搜索" onclick={clear}>✕</button>
    {/if}
  </form>

  {#if visible}
    <div class="results" role="listbox" aria-label="搜索结果">
      {#if hits.length === 0}
        <p class="none">没有匹配「{query}」的设置项</p>
      {:else}
        {#each hits as hit, index (hit.id)}
          <button
            type="button"
            role="option"
            aria-selected={index === active}
            class="hit"
            class:active={index === active}
            onmousedown={(event) => {
              event.preventDefault();
              pick(hit);
            }}
            onmouseenter={() => (active = index)}
          >
            <span class="hit-label">{hit.label}</span>
            <span class="hit-section">{hit.sectionLabel}</span>
          </button>
        {/each}
      {/if}
    </div>
  {/if}
</div>

<style>
  .search-wrap { position: relative; width: 190px; max-width: 100%; }

  .search {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 28px;
    padding: 0 8px;
    border: 1px solid var(--hairline);
    border-radius: var(--r-control);
    background: var(--fill);
    transition: border-color var(--dur-fast) var(--ease), background var(--dur-fast) var(--ease);
  }

  .search:focus-within { border-color: color-mix(in srgb, var(--accent) 55%, transparent); background: var(--control); box-shadow: 0 0 0 3px color-mix(in srgb, var(--accent) 16%, transparent); }
  .magnify { display: inline-flex; color: var(--ink-3); }

  input {
    flex: 1 1 auto;
    min-width: 0;
    border: 0;
    background: transparent;
    color: var(--ink);
    font: inherit;
    font-size: 12px;
    padding: 0;
  }

  input:focus { outline: none; }
  input::placeholder { color: var(--ink-3); }

  .clear {
    appearance: none;
    border: 0;
    background: transparent;
    color: var(--ink-3);
    font-size: 11.5px;
    padding: 3px;
    border-radius: 4px;
    cursor: pointer;
    line-height: 1;
  }

  .clear:hover { color: var(--ink); background: color-mix(in srgb, var(--ink) 7%, transparent); }

  .results {
    position: absolute;
    top: 32px;
    right: 0;
    z-index: 20;
    width: 264px;
    padding: 4px;
    border-radius: 10px;
    background: var(--raised);
    border: 1px solid var(--hairline);
    box-shadow: var(--shadow-pop);
  }

  .hit {
    appearance: none;
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    height: 28px;
    padding: 0 8px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--ink);
    font: inherit;
    font-size: 12px;
    text-align: left;
    cursor: pointer;
  }

  .hit.active { background: var(--selected); color: var(--selected-ink); }
  .hit-label { flex: 1 1 auto; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .hit-section { flex: 0 0 auto; font-size: 11px; color: var(--ink-3); }
  .none { margin: 0; padding: 8px; font-size: 11.5px; color: var(--ink-3); text-align: center; }
</style>
