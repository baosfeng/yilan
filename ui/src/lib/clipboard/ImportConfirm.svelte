<script lang="ts">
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
</script>

<div class="mask" role="dialog" aria-modal="true" aria-label="确认导入备份" data-testid="import-confirm">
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
    background: rgba(15, 23, 42, 0.28);
    backdrop-filter: blur(1.5px);
  }

  .sheet {
    width: 100%;
    max-width: 360px;
    padding: 14px 16px 12px;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--card);
    box-shadow: 0 14px 40px rgba(15, 23, 42, 0.26);
    color: var(--ink);
  }

  h2 { margin: 0 0 6px; font-size: 13px; font-weight: 650; }
  .lead { margin: 0 0 10px; font-size: 10.5px; line-height: 1.45; color: var(--ink-3); }

  dl { display: grid; gap: 6px; margin: 0 0 12px; }
  dl > div { display: grid; grid-template-columns: 68px 1fr; gap: 6px; align-items: baseline; }
  dt { font-size: 10px; color: var(--ink-3); }
  dd {
    margin: 0;
    font-size: 10.5px;
    color: var(--ink-2);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .error { margin: 0 0 10px; font-size: 10.5px; color: var(--red); }

  .actions { display: flex; justify-content: flex-end; gap: 7px; }

  button {
    font: inherit;
    font-size: 11px;
    line-height: 20px;
    padding: 0 11px;
    border-radius: 7px;
    cursor: pointer;
  }

  .ghost { border: 1px solid var(--line); background: var(--card); color: var(--ink-2); }
  .ghost:hover { border-color: color-mix(in srgb, var(--ink) 24%, var(--line)); color: var(--ink); }

  .primary {
    border: 1px solid color-mix(in srgb, var(--blue) 55%, var(--line));
    background: color-mix(in srgb, var(--blue) 12%, var(--card));
    color: color-mix(in srgb, var(--blue) 88%, var(--ink));
    font-weight: 600;
  }

  .primary:disabled { opacity: 0.55; cursor: default; }

  button:focus-visible {
    outline: 2px solid color-mix(in srgb, var(--blue) 55%, transparent);
    outline-offset: 1px;
  }
</style>
