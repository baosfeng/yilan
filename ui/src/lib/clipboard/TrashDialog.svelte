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

  async function load(): Promise<void> {
    try {
      items = await api.clipboardTrash();
    } catch {
      notice = "最近删除读取失败";
    }
    loading = false;
  }

  onMount(() => {
    void load();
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

<div class="mask" role="dialog" aria-modal="true" aria-label="最近删除" data-testid="trash-dialog">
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
    position: fixed; inset: 0; z-index: 32; display: flex; align-items: center; justify-content: center;
    padding: 18px; background: rgba(15, 23, 42, 0.28); backdrop-filter: blur(1.5px);
  }
  .sheet {
    width: 100%; max-width: 420px; max-height: 86%; display: flex; flex-direction: column; gap: 7px;
    padding: 12px 14px; border: 1px solid var(--line); border-radius: 10px; background: var(--card);
    box-shadow: 0 14px 40px rgba(15, 23, 42, 0.26); color: var(--ink);
  }
  header { display: flex; align-items: flex-start; justify-content: space-between; gap: 8px; }
  h2 { margin: 0; font-size: 13px; font-weight: 650; }
  .sub { margin: 2px 0 0; font-size: 10px; color: var(--ink-3); }
  .close { border: 0; background: transparent; color: var(--ink-3); font-size: 18px; line-height: 1; cursor: pointer; }
  .list { flex: 1 1 auto; min-height: 0; overflow-y: auto; display: flex; flex-direction: column; gap: 6px; }
  .item { padding: 6px 9px; border: 1px solid var(--line); border-radius: 8px; background: rgba(255, 255, 255, 0.5); }
  .meta { display: flex; align-items: center; gap: 5px; font-size: 9.5px; color: var(--ink-3); }
  .meta strong { color: var(--ink-2); font-size: 10px; }
  .sep { color: rgba(15, 23, 42, 0.2); }
  .body { margin: 3px 0 5px; font-size: 10.5px; line-height: 1.4; color: var(--ink-2); white-space: pre-wrap; overflow-wrap: anywhere; max-height: 42px; overflow: hidden; }
  .item-actions { display: flex; justify-content: flex-end; }
  .hint { margin: 24px 0; text-align: center; font-size: 11px; color: var(--ink-3); }
  .notice { margin: 0; font-size: 10px; color: var(--ink-2); }
  footer { display: flex; justify-content: space-between; gap: 6px; }
  button { font: inherit; font-size: 10.5px; line-height: 20px; padding: 0 9px; border-radius: 6px; border: 1px solid var(--line); background: var(--card); color: var(--ink-2); cursor: pointer; }
  button.small { line-height: 18px; padding: 0 8px; }
  button.primary { color: var(--blue); border-color: color-mix(in srgb, var(--blue) 36%, var(--line)); background: color-mix(in srgb, var(--blue) 8%, var(--card)); font-weight: 600; }
  button.danger { color: color-mix(in srgb, var(--red) 88%, var(--ink)); border-color: color-mix(in srgb, var(--red) 34%, var(--line)); }
  button.danger:hover:not(:disabled) { background: color-mix(in srgb, var(--red) 8%, var(--card)); }
  button:disabled { opacity: 0.5; cursor: default; }
  button:focus-visible { outline: 2px solid color-mix(in srgb, var(--blue) 55%, transparent); outline-offset: 1px; }
</style>
