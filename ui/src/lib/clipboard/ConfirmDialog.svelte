<script lang="ts">
  /// 破坏性操作确认浮层（M12.7）：批量删除 / 清空最近删除共用。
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
</script>

<div class="mask" role="dialog" aria-modal="true" aria-label={title} data-testid="confirm-dialog">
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
    position: fixed; inset: 0; z-index: 60; display: flex; align-items: center;
    justify-content: center; padding: 18px; background: rgba(15, 23, 42, 0.3);
    backdrop-filter: blur(1.5px);
  }
  .sheet {
    width: 100%; max-width: 330px; padding: 14px 16px 12px; border: 1px solid var(--line);
    border-radius: 10px; background: var(--card); box-shadow: 0 14px 40px rgba(15, 23, 42, 0.26);
    color: var(--ink);
  }
  h2 { margin: 0 0 6px; font-size: 13px; font-weight: 650; }
  .lead { margin: 0 0 12px; font-size: 11px; line-height: 1.5; color: var(--ink-2); }
  .actions { display: flex; justify-content: flex-end; gap: 7px; }
  button {
    font: inherit; font-size: 11px; line-height: 20px; padding: 0 11px; border-radius: 7px; cursor: pointer;
  }
  .ghost { border: 1px solid var(--line); background: var(--card); color: var(--ink-2); }
  .primary {
    border: 1px solid color-mix(in srgb, var(--blue) 55%, var(--line));
    background: color-mix(in srgb, var(--blue) 12%, var(--card));
    color: color-mix(in srgb, var(--blue) 88%, var(--ink)); font-weight: 600;
  }
  .danger {
    border: 1px solid color-mix(in srgb, var(--red) 55%, var(--line));
    background: color-mix(in srgb, var(--red) 10%, var(--card));
    color: color-mix(in srgb, var(--red) 88%, var(--ink)); font-weight: 600;
  }
  button:disabled { opacity: 0.55; cursor: default; }
  button:focus-visible { outline: 2px solid color-mix(in srgb, var(--blue) 55%, transparent); outline-offset: 1px; }
</style>
