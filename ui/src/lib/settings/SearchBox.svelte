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
      <svg width="11" height="11" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.4">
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
  .search-wrap { position: relative; width: 208px; }

  .search {
    display: flex;
    align-items: center;
    gap: 5px;
    height: 24px;
    padding: 0 7px;
    border: 1px solid var(--set-card-border);
    border-radius: 7px;
    background: var(--set-card);
  }

  .search:focus-within { border-color: color-mix(in srgb, var(--blue) 45%, transparent); box-shadow: 0 0 0 2px color-mix(in srgb, var(--blue) 12%, transparent); }
  .magnify { display: inline-flex; color: var(--ink-3); }

  input {
    flex: 1 1 auto;
    min-width: 0;
    border: 0;
    background: transparent;
    color: var(--ink);
    font: inherit;
    font-size: 11.5px;
    padding: 0;
  }

  input:focus { outline: none; }
  input::placeholder { color: var(--ink-3); }

  .clear {
    appearance: none;
    border: 0;
    background: transparent;
    color: var(--ink-3);
    font-size: 10px;
    padding: 2px;
    cursor: pointer;
    line-height: 1;
  }

  .clear:hover { color: var(--ink); }

  .results {
    position: absolute;
    top: 28px;
    right: 0;
    z-index: 20;
    width: 264px;
    padding: 4px;
    border-radius: 9px;
    background: var(--set-card);
    border: 1px solid var(--set-card-border);
    box-shadow: 0 10px 28px rgba(15, 23, 42, 0.16);
  }

  .hit {
    appearance: none;
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    height: 26px;
    padding: 0 7px;
    border: 0;
    border-radius: 5px;
    background: transparent;
    color: var(--ink);
    font: inherit;
    font-size: 11.5px;
    text-align: left;
    cursor: pointer;
  }

  .hit.active { background: var(--set-selected); }
  .hit-label { flex: 1 1 auto; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .hit-section { flex: 0 0 auto; font-size: 10px; color: var(--ink-3); }
  .none { margin: 0; padding: 8px; font-size: 11px; color: var(--ink-3); text-align: center; }
</style>
