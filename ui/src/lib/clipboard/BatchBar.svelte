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
    flex: 0 0 102px; height: 102px; min-height: 102px; display: flex; flex-direction: column;
    justify-content: space-between; gap: 4px; padding: 10px 14px 10px; border-top: 1px solid var(--line);
    background: color-mix(in srgb, var(--blue) 4%, rgba(255, 255, 255, 0.62));
  }
  .row { display: flex; align-items: center; gap: 8px; font-size: 11px; color: var(--ink-2); }
  .row strong { font-size: 12px; font-weight: 650; color: var(--ink); }
  .link { border: 0; background: transparent; color: var(--blue); font: inherit; font-size: 10.5px; cursor: pointer; padding: 0; }
  .hint { margin-left: auto; font-size: 9.5px; color: var(--ink-3); white-space: nowrap; }
  .actions { display: flex; justify-content: flex-end; gap: 6px; }
  .actions button {
    appearance: none; border: 1px solid var(--line); background: var(--card); color: var(--ink-2);
    font: inherit; font-size: 10.5px; line-height: 18px; padding: 0 9px; border-radius: 6px; cursor: pointer;
  }
  .actions button:hover:not(:disabled) { color: var(--blue); border-color: color-mix(in srgb, var(--blue) 36%, var(--line)); }
  .actions button:disabled { opacity: 0.45; cursor: default; }
  .actions button.primary { color: var(--blue); border-color: color-mix(in srgb, var(--blue) 34%, var(--line)); font-weight: 600; }
  .actions button.danger:hover:not(:disabled) { color: var(--red); border-color: color-mix(in srgb, var(--red) 40%, var(--line)); }
  .actions button:focus-visible, .link:focus-visible { outline: 2px solid color-mix(in srgb, var(--blue) 55%, transparent); outline-offset: 1px; }
</style>
