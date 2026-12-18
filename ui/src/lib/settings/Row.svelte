<script lang="ts">
  /// 设置行（契约 §1 度量）：行高 34 / 行名 12 / 行值 11.5 等宽；相邻行之间 1pt hairline。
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
    min-height: 34px;
    padding: 4px 10px;
    border-radius: 5px;
    scroll-margin: 80px;
  }

  .row + :global(.row),
  :global(.row) + .row {
    box-shadow: inset 0 1px 0 var(--set-row-line);
  }

  .row:hover { background: color-mix(in srgb, var(--ink-3) 5%, transparent); }

  .label { flex: 1 1 auto; min-width: 0; display: flex; flex-direction: column; gap: 1px; }
  .name { font-size: 12px; color: var(--ink); }
  /* 不叫 .hint：snip/overlay.css 是全局样式且 .hint 是顶部浮条（position:absolute）。 */
  .row-hint {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    font-size: 10.5px;
    line-height: 1.35;
    color: var(--ink-3);
    overflow: hidden;
    overflow-wrap: anywhere;
    white-space: normal;
  }
  .ctl { flex: 0 0 auto; display: flex; align-items: center; gap: 6px; justify-content: flex-end; max-width: 62%; }
  .value { font-size: 11.5px; font-variant-numeric: tabular-nums; color: var(--ink-2); }
  .row.dimmed .name { color: var(--ink-3); }
</style>
