<script lang="ts">
  /// 破坏性操作确认浮层（M12.7）：批量删除 / 清空最近删除共用。
  import { onMount } from "svelte";

  let {
    title,
    message,
    confirmLabel = "确认",
    danger = false,
    busy = false,
    onconfirm,
    oncancel,
  }: {
    title: string;
    message: string;
    confirmLabel?: string;
    danger?: boolean;
    busy?: boolean;
    onconfirm: () => void;
    oncancel: () => void;
  } = $props();

  let dialogEl: HTMLElement | undefined = $state();
  let returnFocus: HTMLElement | null = null;

  /// 只在最内层弹层处理 Esc：嵌套在最近删除里时外层面板让位；busy 与禁用取消按钮一致。
  function onWindowKeydown(event: KeyboardEvent): void {
    if (event.key !== "Escape" || event.defaultPrevented || busy) return;
    const target = event.target instanceof Element ? event.target : null;
    const owner = target?.closest('[role="dialog"]');
    if (owner && dialogEl && owner !== dialogEl) return;
    event.preventDefault();
    event.stopPropagation();
    oncancel();
  }

  onMount(() => {
    const active = document.activeElement;
    if (active instanceof HTMLElement && active !== document.body && active.isConnected) returnFocus = active;
    dialogEl?.focus();
    window.addEventListener("keydown", onWindowKeydown, true);
    return () => {
      window.removeEventListener("keydown", onWindowKeydown, true);
      if (returnFocus?.isConnected) returnFocus.focus();
    };
  });
</script>

<div class="mask" role="dialog" aria-modal="true" aria-label={title} data-testid="confirm-dialog" bind:this={dialogEl} tabindex="-1">
  <div class="sheet">
    <h2>{title}</h2>
    <p class="lead">{message}</p>
    <div class="actions">
      <button type="button" class="ghost" onclick={oncancel} disabled={busy}>取消</button>
      <button type="button" class:danger class:primary={!danger} disabled={busy} onclick={onconfirm}>
        {busy ? "处理中…" : confirmLabel}
      </button>
    </div>
  </div>
</div>

<style>
  .mask {
    position: fixed;
    inset: 0;
    z-index: 60;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 18px;
    background: var(--scrim);
  }

  .mask:focus { outline: none; }

  .sheet {
    width: 100%;
    max-width: 340px;
    padding: 14px 16px 12px;
    border: 1px solid var(--hairline);
    border-radius: var(--r-card);
    background: linear-gradient(var(--raised), var(--raised)), var(--raised);
    box-shadow: var(--shadow-pop);
    color: var(--ink);
  }

  h2 { margin: 0 0 6px; font-size: 15px; font-weight: 700; letter-spacing: -0.01em; }
  .lead { margin: 0 0 12px; font-size: 12px; line-height: 1.5; color: var(--ink-2); }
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
  .ghost:hover { color: var(--ink); border-color: var(--hairline-strong); }

  .primary {
    border: 0;
    background: var(--accent);
    color: var(--on-accent);
    font-weight: 600;
  }

  .primary:hover { background: var(--accent-hover); }

  .danger {
    border: 0;
    background: var(--danger-fill);
    color: var(--on-accent);
    font-weight: 600;
  }

  button:disabled { opacity: 0.55; cursor: default; }
  button:focus-visible { outline: 2px solid color-mix(in srgb, var(--accent) 55%, transparent); outline-offset: 1px; }
</style>
