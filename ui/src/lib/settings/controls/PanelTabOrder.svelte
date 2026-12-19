<script lang="ts">
  /// 面板分页顺序：只重排不隐藏；↑↓ 交换相邻页，写回完整顺序（沿用 OrderedMetrics 的列表样式）。
  import { movePanelTab, resolvePanelTabs } from "../panelOrder";

  let {
    options,
    value,
    onchange,
  }: { options: { id: string; label: string }[]; value: string[]; onchange: (value: string[]) => void } = $props();

  const ordered = $derived(resolvePanelTabs(value, options));
</script>

<div class="ordered">
  {#each ordered as tab, index (tab.id)}
    <div class="item">
      <span class="index">{index + 1}</span>
      <span class="label">{tab.label}</span>
      <div class="order">
        <button
          type="button"
          aria-label="上移 {tab.label}"
          disabled={index === 0}
          onclick={() => onchange(movePanelTab(value, options, tab.id, -1))}>↑</button
        >
        <button
          type="button"
          aria-label="下移 {tab.label}"
          disabled={index === ordered.length - 1}
          onclick={() => onchange(movePanelTab(value, options, tab.id, 1))}>↓</button
        >
      </div>
    </div>
  {/each}
</div>

<style>
  .ordered { display: flex; flex-direction: column; }

  .item {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 36px;
    padding: 0 12px;
  }

  .item + .item { box-shadow: inset 0 1px 0 var(--hairline); }
  .index { width: 16px; font-size: 11.5px; font-variant-numeric: tabular-nums; color: var(--ink-3); text-align: right; }
  .label { flex: 1 1 auto; font-size: 12.5px; color: var(--ink); }
  .order { display: inline-flex; gap: 4px; }

  .order button {
    appearance: none;
    width: 24px;
    height: 24px;
    border: 1px solid var(--hairline);
    border-radius: 6px;
    background: var(--control);
    box-shadow: var(--control-highlight);
    color: var(--ink-2);
    font-size: 12px;
    line-height: 1;
    cursor: pointer;
  }

  .order button:hover:not(:disabled) { color: var(--accent-ink); border-color: color-mix(in srgb, var(--accent) 45%, transparent); }
  .order button:disabled { opacity: 0.35; cursor: default; }
</style>
