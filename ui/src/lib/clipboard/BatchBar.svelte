<script lang="ts">
  /// 多选底部栏（M12.7）：与 DetailStrip 同高（102pt），选中态时替代它。
  let {
    count,
    total,
    allSelected,
    busy = false,
    onselectall,
    onpin,
    onunpin,
    ondelete,
    onexit,
  }: {
    count: number;
    total: number;
    allSelected: boolean;
    busy?: boolean;
    onselectall: () => void;
    onpin: () => void;
    onunpin: () => void;
    ondelete: () => void;
    onexit: () => void;
  } = $props();
</script>

<section class="batch" data-testid="batch-bar" aria-label="多选批量操作">
  <div class="row">
    <strong>已选 {count} / {total} 条</strong>
    <button type="button" class="link" onclick={onselectall}>{allSelected ? "取消全选" : "全选"}</button>
    <span class="hint">⌘A 全选 · 点卡片切换</span>
  </div>
  <div class="actions">
    <button type="button" disabled={busy || count === 0} onclick={onpin}>收藏</button>
    <button type="button" disabled={busy || count === 0} onclick={onunpin}>取消收藏</button>
    <button type="button" class="danger" disabled={busy || count === 0} onclick={ondelete}>删除</button>
    <button type="button" class="primary" onclick={onexit}>完成</button>
  </div>
</section>

<style>
  .batch {
    flex: 0 0 auto;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    gap: 10px;
    margin: 0 8px 6px;
    padding: 10px 12px 12px;
    border: 1px solid var(--hairline);
    border-radius: var(--r-card);
    background: var(--raised);
    box-shadow: var(--shadow-pop), inset 0 0.5px 0 var(--card-highlight);
  }

  .row { display: flex; align-items: center; gap: 8px; font-size: 11.5px; color: var(--ink-2); }
  .row strong { font-size: 13px; font-weight: 650; color: var(--ink); font-variant-numeric: tabular-nums; }
  .link { border: 0; background: transparent; color: var(--accent-ink); font: inherit; font-size: 12px; cursor: pointer; padding: 0; }
  .hint { margin-left: auto; font-size: 11.5px; color: var(--ink-3); white-space: nowrap; }
  .actions { display: flex; justify-content: flex-end; gap: 6px; }

  .actions button {
    appearance: none;
    height: 26px;
    border: 1px solid var(--hairline);
    background: var(--control);
    color: var(--ink-2);
    font: inherit;
    font-size: 12px;
    line-height: 24px;
    padding: 0 10px;
    border-radius: var(--r-control);
    cursor: pointer;
    white-space: nowrap;
    transition: color var(--dur-fast) var(--ease), border-color var(--dur-fast) var(--ease), background var(--dur-fast) var(--ease);
  }

  .actions button:hover:not(:disabled) { color: var(--ink); border-color: var(--hairline-strong); }
  .actions button:disabled { opacity: 0.45; cursor: default; }
  .actions button.primary { color: var(--on-accent); background: var(--accent); border-color: transparent; font-weight: 600; }
  .actions button.primary:hover:not(:disabled) { background: var(--accent-hover); color: var(--on-accent); }
  .actions button.danger:hover:not(:disabled) { color: var(--danger); border-color: color-mix(in srgb, var(--danger) 40%, var(--hairline)); }
  .actions button:focus-visible, .link:focus-visible { outline: 2px solid color-mix(in srgb, var(--accent) 55%, transparent); outline-offset: 1px; }
</style>
