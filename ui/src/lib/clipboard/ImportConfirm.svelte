<script lang="ts">
  import { onMount } from "svelte";
  import type { ClipImportPreview } from "./types";

  /// 面板内浮层（不用原生 alert）：确认「哪个包 / 多少条 / 备份落哪」后才写库。
  let {
    preview,
    busy,
    onconfirm,
    oncancel,
  }: {
    preview: ClipImportPreview;
    busy: boolean;
    onconfirm: () => void;
    oncancel: () => void;
  } = $props();

  let dialogEl: HTMLElement | undefined = $state();
  let returnFocus: HTMLElement | null = null;

  /// 打开前的焦点元素。从菜单项打开时菜单随状态关闭、焦点落回 body，退回菜单触发按钮。
  function captureReturnFocus(): HTMLElement | null {
    const active = document.activeElement;
    if (active instanceof HTMLElement && active !== document.body && active.isConnected) return active;
    return document.querySelector<HTMLElement>('[aria-haspopup="menu"]');
  }

  /// 只在最内层弹层处理 Esc：捕获阶段拦截并取消（取消按钮在 busy 时也可点）。
  function onWindowKeydown(event: KeyboardEvent): void {
    if (event.key !== "Escape" || event.defaultPrevented) return;
    const target = event.target instanceof Element ? event.target : null;
    const owner = target?.closest('[role="dialog"]');
    if (owner && dialogEl && owner !== dialogEl) return;
    event.preventDefault();
    event.stopPropagation();
    oncancel();
  }

  onMount(() => {
    returnFocus = captureReturnFocus();
    dialogEl?.focus();
    window.addEventListener("keydown", onWindowKeydown, true);
    return () => {
      window.removeEventListener("keydown", onWindowKeydown, true);
      if (returnFocus?.isConnected) returnFocus.focus();
    };
  });
</script>

<div class="mask" role="dialog" aria-modal="true" aria-label="确认导入备份" data-testid="import-confirm" bind:this={dialogEl} tabindex="-1">
  <div class="sheet">
    <h2>导入备份</h2>
    <p class="lead">合并导入：同内容按哈希跳过，不会覆盖已有条目；导入前自动备份现有库。</p>
    <dl>
      <div>
        <dt>来源</dt>
        <dd title={preview.dir}>{preview.dir || "—"}</dd>
      </div>
      <div>
        <dt>内容</dt>
        <dd>{preview.items} 条 · 图片 {preview.images} 张</dd>
      </div>
      <div>
        <dt>导入前备份</dt>
        <dd title={preview.backup_path}>{preview.backup_path || "—"}</dd>
      </div>
    </dl>
    {#if !preview.ok}<p class="error" role="alert">{preview.message}</p>{/if}
    <div class="actions">
      <button type="button" class="ghost" onclick={oncancel}>取消</button>
      <button type="button" class="primary" disabled={busy || !preview.ok} onclick={onconfirm}>
        {busy ? "导入中…" : "开始导入"}
      </button>
    </div>
  </div>
</div>

<style>
  .mask {
    position: fixed;
    inset: 0;
    z-index: 40;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 18px;
    background: var(--scrim);
  }

  .mask:focus { outline: none; }

  .sheet {
    width: 100%;
    max-width: 380px;
    padding: 14px 16px 12px;
    border: 1px solid var(--hairline);
    border-radius: var(--r-card);
    background: linear-gradient(var(--raised), var(--raised)), var(--raised);
    box-shadow: var(--shadow-pop);
    color: var(--ink);
  }

  h2 { margin: 0 0 6px; font-size: 15px; font-weight: 700; letter-spacing: -0.01em; }
  .lead { margin: 0 0 10px; font-size: 12px; line-height: 1.5; color: var(--ink-3); }

  dl { display: grid; gap: 6px; margin: 0 0 12px; }
  dl > div { display: grid; grid-template-columns: 76px 1fr; gap: 8px; align-items: baseline; }
  dt { font-size: 11.5px; color: var(--ink-3); }
  dd {
    margin: 0;
    font-size: 12px;
    color: var(--ink-2);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .error { margin: 0 0 10px; font-size: 12px; color: var(--danger); }

  .actions { display: flex; justify-content: flex-end; gap: 7px; }

  button {
    font: inherit;
    font-size: 12px;
    height: 26px;
    line-height: 24px;
    padding: 0 11px;
    border-radius: var(--r-control);
    cursor: pointer;
    white-space: nowrap;
  }

  .ghost { border: 1px solid var(--hairline); background: var(--control); color: var(--ink-2); }
  .ghost:hover { border-color: var(--hairline-strong); color: var(--ink); }

  .primary {
    border: 0;
    background: var(--accent);
    color: var(--on-accent);
    font-weight: 600;
  }

  .primary:hover:not(:disabled) { background: var(--accent-hover); }

  .primary:disabled { opacity: 0.55; cursor: default; }

  button:focus-visible {
    outline: 2px solid color-mix(in srgb, var(--accent) 55%, transparent);
    outline-offset: 1px;
  }
</style>
