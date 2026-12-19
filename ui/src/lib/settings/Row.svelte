<script lang="ts">
  /// 设置行（契约 §1 度量）：行最小高 40 / 行名 12.5 / hint 11 / 行值 12；相邻行之间 1pt hairline。
  /// 行内是独立设置项，所以要画分隔线（与面板卡内不画线的有意偏离，见设计规格）。
  import type { Snippet } from "svelte";

  let {
    title,
    hint = "",
    value = "",
    anchor = "",
    dimmed = false,
    children,
  }: {
    title: string;
    hint?: string;
    value?: string;
    anchor?: string;
    dimmed?: boolean;
    children?: Snippet;
  } = $props();
</script>

<div
  class="row"
  class:dimmed
  id={anchor ? `row-${anchor}` : undefined}
>
  <div class="label">
    <span class="name">{title}</span>
    {#if hint}<span class="row-hint" title={hint}>{hint}</span>{/if}
  </div>
  <div class="ctl">
    {#if children}
      {@render children()}
    {:else}
      <span class="value">{value || "—"}</span>
    {/if}
  </div>
</div>

<style>
  .row {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 40px;
    padding: 7px 12px;
    scroll-margin: 80px;
  }

  .row + :global(.row),
  :global(.row) + .row {
    box-shadow: inset 0 1px 0 var(--hairline);
  }

  .row:hover { background: color-mix(in srgb, var(--ink) 4%, transparent); }

  .label { flex: 1 1 auto; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .name { font-size: 12.5px; font-weight: 500; line-height: 1.35; color: var(--ink); }
  /* 不叫 .hint：snip/overlay.css 是全局样式且 .hint 是顶部浮条（position:absolute）。 */
  .row-hint {
    font-size: 11px;
    line-height: 1.45;
    color: var(--ink-3);
    overflow-wrap: anywhere;
    white-space: normal;
  }
  .ctl { flex: 0 0 auto; display: flex; align-items: center; gap: 6px; justify-content: flex-end; max-width: 64%; }
  .value { font-size: 12px; font-variant-numeric: tabular-nums; color: var(--ink-2); }
  .row.dimmed .name { color: var(--ink-3); }
</style>
