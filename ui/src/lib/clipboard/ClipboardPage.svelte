<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import type { ClipFilter, ClipItem, ClipSettings, ClipStack, ClipStatus } from "./types";
  import * as api from "./api";
  import ClipCard from "./ClipCard.svelte";
  import DetailStrip from "./DetailStrip.svelte";
  import FilterChips from "./FilterChips.svelte";
  import StackBar from "./StackBar.svelte";
  import { isMockMode } from "../mock";

  /// 视图状态。列表、栈、状态全部来自命令层；mock 与真实后端同一条路径。
  let items = $state<ClipItem[]>([]);
  let status = $state<ClipStatus | null>(null);
  let settings = $state<ClipSettings | null>(null);
  let stack = $state<ClipStack>({ ordered_ids: [], total: 0 });
  let filter = $state<ClipFilter>("all");
  let query = $state("");
  let searchOpen = $state(false);
  let selectedId = $state<string | null>(null);
  let loading = $state(true);
  let failed = $state(false);
  let toast = $state<string | null>(null);

  let searchEl: HTMLInputElement | undefined = $state();
  let listEl: HTMLDivElement | undefined = $state();

  const selected = $derived(items.find((item) => item.id === selectedId) ?? null);
  const selectedIndex = $derived(items.findIndex((item) => item.id === selectedId));
  /// 后端只认 all/text/image/file；pinned 在结果集上过滤。
  const kindParam = $derived(filter === "pinned" ? "all" : filter);
  const canPaste = $derived(status?.accessibility !== false);
  const countText = $derived(status ? `${status.item_count} / ${settings?.max_items ?? "—"}` : "— / —");
  const filtering = $derived(filter !== "all" || query.trim() !== "");

  const emptyText = $derived.by(() => {
    if (failed || status?.db_ready === false) return "历史暂不可用";
    if (filtering) return "没有匹配条目";
    return "暂无剪贴板记录";
  });

  let loadSeq = 0;
  let searchTimer: ReturnType<typeof setTimeout> | undefined;
  let toastTimer: ReturnType<typeof setTimeout> | undefined;

  async function loadList(): Promise<void> {
    const seq = ++loadSeq;
    const q = query.trim();
    const kind = kindParam;
    const rows = q ? await api.clipboardSearch(q, kind, 100) : await api.clipboardList(kind, 200, 0);
    if (seq !== loadSeq) return;
    items = filter === "pinned" ? rows.filter((row) => row.is_pinned) : rows;
    if (!items.some((row) => row.id === selectedId)) selectedId = items[0]?.id ?? null;
  }

  async function reload(): Promise<void> {
    loading = true;
    try {
      await loadList();
      failed = false;
    } catch {
      failed = true;
      items = [];
      selectedId = null;
    }
    loading = false;
  }

  /// 状态与设置只影响页头/按钮文案，拿不到不阻断列表。
  async function refreshMeta(): Promise<void> {
    try {
      const [nextStatus, nextSettings, nextStack] = await Promise.all([
        api.clipboardStatus(),
        api.clipboardSettings(),
        api.clipboardStackList(),
      ]);
      status = nextStatus;
      settings = nextSettings;
      stack = nextStack;
    } catch {
      /* 保持上一次的元信息，列表仍可用 */
    }
  }

  onMount(() => {
    void refreshMeta();
    void reload();
    if (isMockMode) return;
    let disposed = false;
    const stops: (() => void)[] = [];
    listen("clipboard:changed", () => {
      void reload();
      void refreshMeta();
    })
      .then((un) => (disposed ? un() : stops.push(un)))
      .catch(() => {});
    listen<ClipStatus>("clipboard:status", (event) => {
      status = event.payload;
    })
      .then((un) => (disposed ? un() : stops.push(un)))
      .catch(() => {});
    return () => {
      disposed = true;
      for (const stop of stops) stop();
    };
  });

  function showToast(message: string): void {
    toast = message;
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => {
      toast = null;
    }, 2400);
  }

  function setFilter(next: ClipFilter): void {
    if (filter === next) return;
    filter = next;
    void reload();
  }

  function cycleFilter(delta: number): void {
    const order: ClipFilter[] = ["all", "text", "image", "file", "pinned"];
    const index = order.indexOf(filter);
    setFilter(order[(index + delta + order.length) % order.length]);
  }

  function openSearch(): void {
    searchOpen = true;
    queueMicrotask(() => searchEl?.focus());
  }

  function closeSearch(): void {
    searchOpen = false;
    searchEl?.blur();
  }

  function queueSearch(): void {
    clearTimeout(searchTimer);
    searchTimer = setTimeout(() => {
      void reload();
    }, 150);
  }

  function clearQuery(): void {
    query = "";
    void reload();
    searchEl?.focus();
  }

  function select(id: string): void {
    selectedId = id;
  }

  function moveSelection(delta: number): void {
    if (items.length === 0) return;
    const base = selectedIndex < 0 ? (delta > 0 ? -1 : items.length) : selectedIndex;
    const next = Math.max(0, Math.min(items.length - 1, base + delta));
    selectedId = items[next].id;
  }

  function selectAt(index: number): void {
    const target = items[index];
    if (target) selectedId = target.id;
  }

  function selectEdge(which: "first" | "last"): void {
    const target = which === "first" ? items[0] : items[items.length - 1];
    if (target) selectedId = target.id;
  }

  async function copyItem(item: ClipItem): Promise<void> {
    try {
      const result = await api.clipboardPaste(item.id, "copy");
      showToast(result.message || "已复制");
    } catch {
      showToast("复制失败");
    }
  }

  async function pasteItem(item: ClipItem): Promise<void> {
    try {
      const result = await api.clipboardPaste(item.id, "paste");
      if (result.outcome === "pasted") {
        showToast(result.message || "已粘贴");
        return;
      }
      showToast(result.message || (result.outcome === "copied_only" ? "内容已复制，请手动粘贴" : "粘贴失败"));
    } catch {
      showToast("粘贴失败");
    }
  }

  async function togglePin(item: ClipItem): Promise<void> {
    try {
      await api.clipboardSetPinned(item.id, !item.is_pinned);
      await Promise.all([reload(), refreshMeta()]);
      showToast(item.is_pinned ? "已取消收藏" : "已收藏");
    } catch {
      showToast("收藏失败");
    }
  }

  async function deleteItem(item: ClipItem): Promise<void> {
    try {
      await api.clipboardDelete(item.id);
      await Promise.all([reload(), refreshMeta()]);
      showToast("已删除");
    } catch {
      showToast("删除失败");
    }
  }

  async function pushItem(item: ClipItem): Promise<void> {
    try {
      stack = await api.clipboardStackPush(item.id);
      await reload();
      showToast(item.stack_position ? "已在粘贴栈中" : "已加入粘贴栈");
    } catch {
      showToast("入栈失败");
    }
  }

  async function clearStack(): Promise<void> {
    try {
      stack = await api.clipboardStackClear();
      await reload();
      showToast("粘贴栈已清空");
    } catch {
      showToast("清空失败");
    }
  }

  function isTyping(target: EventTarget | null): boolean {
    const el = target as HTMLElement | null;
    return !!el && (el.tagName === "INPUT" || el.tagName === "TEXTAREA" || el.isContentEditable);
  }

  function onKeydown(event: KeyboardEvent): void {
    const mod = event.metaKey || event.ctrlKey;
    const typing = isTyping(event.target);

    if (event.key === "Escape") {
      event.preventDefault();
      if (searchOpen) closeSearch();
      else void api.closePanel();
      return;
    }
    if (mod && event.key.toLowerCase() === "f") {
      event.preventDefault();
      openSearch();
      return;
    }
    if (mod && /^[1-9]$/.test(event.key)) {
      event.preventDefault();
      selectAt(Number(event.key) - 1);
      return;
    }
    if (mod && event.key.toLowerCase() === "v") {
      if (typing) return;
      event.preventDefault();
      if (selected) void pasteItem(selected);
      return;
    }
    if (typing) return;

    switch (event.key) {
      case "ArrowDown":
      case "ArrowRight":
        event.preventDefault();
        moveSelection(1);
        break;
      case "ArrowUp":
      case "ArrowLeft":
        event.preventDefault();
        moveSelection(-1);
        break;
      case "Home":
        event.preventDefault();
        selectEdge("first");
        break;
      case "End":
        event.preventDefault();
        selectEdge("last");
        break;
      case "Enter":
        event.preventDefault();
        if (selected) void pasteItem(selected);
        break;
      case "Delete":
      case "Backspace":
        event.preventDefault();
        if (selected) void deleteItem(selected);
        break;
      case "Tab": {
        const el = event.target as HTMLElement | null;
        if (!(el === document.body || (listEl && listEl.contains(el)))) break;
        event.preventDefault();
        cycleFilter(event.shiftKey ? -1 : 1);
        break;
      }
      default:
        if (event.key.toLowerCase() === "p") {
          event.preventDefault();
          if (selected) void togglePin(selected);
        }
    }
  }

  /// 选中项变化后把它滚进可视区；外层容器都不滚动，列表自己滚。
  $effect(() => {
    const id = selectedId;
    if (!id || !listEl) return;
    const card = listEl.querySelector<HTMLElement>(`[data-clip-id="${CSS.escape(id)}"]`);
    card?.scrollIntoView({ block: "nearest" });
  });
</script>

<svelte:window onkeydown={onKeydown} />

<div class="page" data-testid="clipboard-page">
  <header class="pagehead">
    <h1>剪贴板</h1>
    <span class="count" title="历史条数 / 上限">{countText}</span>
    <button
      type="button"
      class="search-toggle"
      class:active={searchOpen}
      aria-label={searchOpen ? "收起搜索" : "搜索剪贴板"}
      title="搜索（⌘F）"
      onclick={() => (searchOpen ? closeSearch() : openSearch())}
    >
      <svg viewBox="0 0 14 14" aria-hidden="true">
        <circle cx="6.2" cy="6.2" r="4" fill="none" stroke="currentColor" stroke-width="1.4" />
        <path d="m9.4 9.4 3 3" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" />
      </svg>
    </button>
  </header>

  {#if searchOpen}
    <div class="searchbar">
      <svg viewBox="0 0 14 14" aria-hidden="true">
        <circle cx="6.2" cy="6.2" r="4" fill="none" stroke="currentColor" stroke-width="1.4" />
        <path d="m9.4 9.4 3 3" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" />
      </svg>
      <input
        bind:this={searchEl}
        bind:value={query}
        oninput={queueSearch}
        type="search"
        placeholder="搜索文本、来源 App…"
        aria-label="搜索剪贴板"
        spellcheck="false"
      />
      {#if query}
        <button class="clear" type="button" aria-label="清除搜索" onclick={clearQuery}>×</button>
      {/if}
    </div>
  {/if}

  <FilterChips value={filter} count={items.length} onchange={setFilter} />

  <div class="list" bind:this={listEl} data-testid="clip-list">
    {#if loading && items.length === 0}
      <p class="list-hint">加载中…</p>
    {:else if items.length === 0}
      <div class="empty">
        <svg class="empty-icon" viewBox="0 0 32 32" aria-hidden="true">
          <rect x="7" y="6" width="18" height="22" rx="3" fill="none" stroke="currentColor" stroke-width="1.6" />
          <path d="M12 4.5h8a1.5 1.5 0 0 1 1.5 1.5v2h-11V6A1.5 1.5 0 0 1 12 4.5Z" fill="none" stroke="currentColor" stroke-width="1.6" />
          <path d="M12 14h8M12 19h8M12 24h5" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" />
        </svg>
        <p>{emptyText}</p>
        {#if failed}<p class="empty-sub">数据库不可用时历史列表为空，不显示假数据。</p>{/if}
      </div>
    {:else}
      {#each items as item (item.id)}
        <div class="slot" data-clip-id={item.id}>
          <ClipCard {item} selected={selectedId === item.id} onclick={() => select(item.id)} />
        </div>
      {/each}
    {/if}
  </div>

  {#if stack.total > 0}
    <StackBar {stack} onclear={clearStack} />
  {/if}

  <DetailStrip
    item={selected}
    {canPaste}
    oncopy={copyItem}
    onpaste={pasteItem}
    onpush={pushItem}
    ondelete={deleteItem}
  />

  {#if toast}<div class="toast" role="status" aria-live="polite">{toast}</div>{/if}
</div>

<style>
  .page {
    position: relative;
    height: 100%;
    min-height: 0;
    display: flex;
    flex-direction: column;
    background: var(--bg);
  }

  .pagehead {
    flex: 0 0 auto;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 7px 14px 6px;
  }

  .pagehead h1 { margin: 0; font-size: 14px; font-weight: 650; }

  .count {
    font-size: 10.5px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }

  .search-toggle {
    margin-left: auto;
    width: 24px;
    height: 24px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    padding: 0;
    border: 1px solid transparent;
    border-radius: 7px;
    background: transparent;
    color: var(--ink-2);
    cursor: pointer;
  }

  .search-toggle svg { width: 14px; height: 14px; display: block; }

  .search-toggle:hover {
    background: var(--card);
    border-color: var(--line);
    color: var(--blue);
  }

  .search-toggle.active {
    background: color-mix(in srgb, var(--blue) 8%, var(--card));
    border-color: color-mix(in srgb, var(--blue) 30%, var(--line));
    color: var(--blue);
  }

  .search-toggle:focus-visible {
    outline: 2px solid color-mix(in srgb, var(--blue) 55%, transparent);
    outline-offset: 1px;
  }

  .searchbar {
    flex: 0 0 auto;
    display: flex;
    align-items: center;
    gap: 6px;
    height: 28px;
    margin: 0 14px 6px;
    padding: 0 9px;
    border: 1px solid color-mix(in srgb, var(--blue) 30%, var(--line));
    border-radius: 8px;
    background: var(--card);
    color: var(--ink-3);
  }

  .searchbar svg { width: 13px; height: 13px; flex: 0 0 auto; display: block; }

  .searchbar input {
    flex: 1 1 auto;
    min-width: 0;
    border: 0;
    outline: 0;
    background: transparent;
    color: var(--ink);
    font: inherit;
    font-size: 12px;
    user-select: text;
  }

  .searchbar input::placeholder { color: var(--ink-3); }
  .searchbar input::-webkit-search-cancel-button { display: none; }

  .searchbar .clear {
    flex: 0 0 auto;
    border: 0;
    background: transparent;
    color: var(--ink-3);
    font-size: 14px;
    line-height: 1;
    padding: 0 2px;
    cursor: pointer;
  }

  .searchbar .clear:hover { color: var(--ink); }

  .list {
    flex: 1 1 auto;
    min-height: 0;
    overflow-y: auto;
    overflow-x: hidden;
    padding: 0 14px 4px;
    overscroll-behavior: contain;
  }

  .list::-webkit-scrollbar { width: 4px; }
  .list::-webkit-scrollbar-thumb { border-radius: 4px; background: rgba(15, 23, 42, 0.14); }

  .list-hint { margin: 28px 0; text-align: center; font-size: 11px; color: var(--ink-3); }

  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 7px;
    padding: 44px 16px;
    color: var(--ink-3);
    text-align: center;
  }

  .empty-icon { width: 30px; height: 30px; color: rgba(15, 23, 42, 0.18); }

  .empty p { margin: 0; font-size: 12px; }
  .empty-sub { font-size: 10.5px; color: var(--ink-3); }

  .toast {
    position: absolute;
    left: 50%;
    bottom: 112px;
    transform: translateX(-50%);
    max-width: 82%;
    padding: 4px 10px;
    border-radius: 6px;
    background: rgba(15, 23, 42, 0.86);
    color: #fff;
    font-size: 10.5px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    pointer-events: none;
    box-shadow: 0 4px 14px rgba(15, 23, 42, 0.22);
    z-index: 10;
  }
</style>
