<script lang="ts">
  import { onMount } from "svelte";
  import * as api from "./api";
  import { formatRelativeTime } from "../format";
  import ConfirmDialog from "./ConfirmDialog.svelte";
  import type { ClipItem, ClipKind } from "./types";

  /// 最近删除（M12.7）：软删条目保留 7 天，可恢复或永久清空。
  let { onclose, onchanged }: { onclose: () => void; onchanged: () => void } = $props();

  const KIND_LABEL: Record<ClipKind, string> = { text: "文本", image: "图片", file: "文件" };
  let items = $state<ClipItem[]>([]);
  let loading = $state(true);
  let busy = $state(false);
  let notice = $state<string | null>(null);
  let confirmPurge = $state(false);
  let dialogEl: HTMLElement | undefined = $state();
  let returnFocus: HTMLElement | null = null;

  /// 打开前的焦点元素。从菜单项打开时菜单随状态关闭、焦点落回 body，退回菜单触发按钮。
  function captureReturnFocus(): HTMLElement | null {
    const active = document.activeElement;
    if (active instanceof HTMLElement && active !== document.body && active.isConnected) return active;
    return document.querySelector<HTMLElement>('[aria-haspopup="menu"]');
  }

  /// 只在最内层弹层处理 Esc：嵌套确认框打开时外层让位；捕获阶段拦截，避免上游页面再关一次。
  function onWindowKeydown(event: KeyboardEvent): void {
    if (event.key !== "Escape" || event.defaultPrevented) return;
    const target = event.target instanceof Element ? event.target : null;
    const owner = target?.closest('[role="dialog"]');
    if (owner && dialogEl && owner !== dialogEl) return;
    event.preventDefault();
    event.stopPropagation();
    onclose();
  }

  async function load(): Promise<void> {
    try {
      items = await api.clipboardTrash();
    } catch {
      notice = "最近删除读取失败";
    }
    loading = false;
  }

  onMount(() => {
    returnFocus = captureReturnFocus();
    dialogEl?.focus();
    window.addEventListener("keydown", onWindowKeydown, true);
    void load();
    return () => {
      window.removeEventListener("keydown", onWindowKeydown, true);
      if (returnFocus?.isConnected) returnFocus.focus();
    };
  });

  async function restore(id: string): Promise<void> {
    if (busy) return;
    busy = true;
    try {
      const count = await api.clipboardRestore([id]);
      notice = count > 0 ? "已恢复到剪贴板列表" : "条目已不存在";
      await load();
      if (count > 0) onchanged();
    } catch {
      notice = "恢复失败";
    }
    busy = false;
  }

  async function purge(): Promise<void> {
    if (busy) return;
    busy = true;
    try {
      const count = await api.clipboardPurgeTrash();
      notice = `已永久删除 ${count} 条（图片文件同时回收）`;
      confirmPurge = false;
      await load();
      if (count > 0) onchanged();
    } catch {
      notice = "清空失败";
    }
    busy = false;
  }
</script>

<div class="mask" role="dialog" aria-modal="true" aria-label="最近删除" data-testid="trash-dialog" bind:this={dialogEl} tabindex="-1">
  <div class="sheet">
    <header>
      <div>
        <h2>最近删除</h2>
        <p class="sub">删除的条目保留 7 天，到期自动清理；期间图片文件保留</p>
      </div>
      <button type="button" class="close" aria-label="关闭最近删除" onclick={onclose}>×</button>
    </header>
    {#if notice}<p class="notice" role="status">{notice}</p>{/if}
    <div class="list">
      {#if loading}
        <p class="hint">加载中…</p>
      {:else if items.length === 0}
        <p class="hint" data-testid="trash-empty">最近删除是空的</p>
      {:else}
        {#each items as item (item.id)}
          <article class="item" data-testid="trash-item">
            <div class="meta">
              <strong>{KIND_LABEL[item.kind]}</strong>
              <span>{item.source_app_name || "—"}</span>
              <span class="sep">·</span>
              <span>{formatRelativeTime(item.created_at)}</span>
            </div>
            <p class="body">{item.text ?? item.preview}</p>
            <div class="item-actions">
              <button type="button" class="primary small" data-testid="trash-restore" disabled={busy} onclick={() => restore(item.id)}>恢复</button>
            </div>
          </article>
        {/each}
      {/if}
    </div>
    <footer>
      <button type="button" class="danger" data-testid="trash-purge" disabled={busy || items.length === 0} onclick={() => (confirmPurge = true)}>清空最近删除</button>
      <button type="button" class="ghost" onclick={onclose}>关闭</button>
    </footer>
  </div>
  {#if confirmPurge}
    <ConfirmDialog
      title="清空最近删除"
      message={`将永久删除 ${items.length} 条并回收对应图片，无法恢复。`}
      confirmLabel="永久删除"
      danger
      {busy}
      onconfirm={purge}
      oncancel={() => (confirmPurge = false)}
    />
  {/if}
</div>

<style>
  .mask {
    position: fixed;
    inset: 0;
    z-index: 32;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 18px;
    background: var(--scrim);
  }

  .mask:focus { outline: none; }

  .sheet {
    width: 100%;
    max-width: 440px;
    max-height: 86%;
    display: flex;
    flex-direction: column;
    gap: 7px;
    padding: 13px 15px 12px;
    border: 1px solid var(--hairline);
    border-radius: var(--r-card);
    background: linear-gradient(var(--raised), var(--raised)), var(--raised);
    box-shadow: var(--shadow-pop);
    color: var(--ink);
  }

  header { display: flex; align-items: flex-start; justify-content: space-between; gap: 8px; }
  h2 { margin: 0; font-size: 15px; font-weight: 700; letter-spacing: -0.01em; }
  .sub { margin: 2px 0 0; font-size: 11.5px; color: var(--ink-3); }
  .close { border: 0; background: transparent; color: var(--ink-3); font-size: 18px; line-height: 1; cursor: pointer; }
  .list { flex: 1 1 auto; min-height: 0; overflow-y: auto; display: flex; flex-direction: column; gap: 6px; }
  .item { padding: 7px 10px; border: 1px solid var(--hairline); border-radius: 9px; background: var(--card); }
  .meta { display: flex; align-items: center; gap: 5px; font-size: 11px; color: var(--ink-3); }
  .meta strong { color: var(--ink-2); font-size: 11.5px; }
  .sep { color: color-mix(in srgb, var(--ink) 24%, transparent); }
  .body { margin: 3px 0 5px; font-size: 12px; line-height: 1.45; color: var(--ink-2); white-space: pre-wrap; overflow-wrap: anywhere; max-height: 46px; overflow: hidden; }
  .item-actions { display: flex; justify-content: flex-end; }
  .hint { margin: 24px 0; text-align: center; font-size: 12px; color: var(--ink-3); }
  .notice { margin: 0; font-size: 11.5px; color: var(--ink-2); }
  footer { display: flex; justify-content: space-between; gap: 6px; }

  button {
    font: inherit;
    font-size: 12px;
    height: 26px;
    line-height: 24px;
    padding: 0 10px;
    border-radius: var(--r-control);
    border: 1px solid var(--hairline);
    background: var(--control);
    color: var(--ink-2);
    cursor: pointer;
    white-space: nowrap;
  }

  button.small { height: 24px; line-height: 22px; padding: 0 8px; font-size: 11.5px; }
  button.primary { color: var(--on-accent); background: var(--accent); border-color: transparent; font-weight: 600; }
  button.primary:hover:not(:disabled) { background: var(--accent-hover); }
  button.danger { color: var(--danger); border-color: color-mix(in srgb, var(--danger) 34%, var(--hairline)); }
  button.danger:hover:not(:disabled) { background: var(--danger-tint); }
  button:disabled { opacity: 0.5; cursor: default; }
  button:focus-visible { outline: 2px solid color-mix(in srgb, var(--accent) 55%, transparent); outline-offset: 1px; }
</style>
