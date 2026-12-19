<script lang="ts">
  import type { Snippet } from "svelte";

  /// 面板内二级页外壳：‹ Token 返回条 + 面包屑 + 纵向滚动内容（不新开窗口）。
  let {
    title,
    subtitle = "",
    onBack,
    children,
  }: {
    title: string;
    subtitle?: string;
    onBack: () => void;
    children: Snippet;
  } = $props();
</script>

<div class="detail" data-testid="token-detail">
  <header class="bar">
    <button class="back" type="button" aria-label="返回 Token" title="返回（Esc）" onclick={onBack} data-testid="token-back">
      <svg viewBox="0 0 16 16" aria-hidden="true">
        <path d="M9.5 3.5 5 8l4.5 4.5" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" />
      </svg>
    </button>
    <span class="crumb">Token</span>
    <span class="sep">›</span>
    <h1>{title}</h1>
    {#if subtitle}<span class="sub">{subtitle}</span>{/if}
  </header>
  <div class="body">
    {@render children()}
  </div>
</div>

<style>
  .detail {
    height: 100%;
    display: flex;
    flex-direction: column;
    min-height: 0;
  }

  .bar {
    flex: 0 0 32px;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 0 1px;
  }

  .back {
    width: 26px;
    height: 26px;
    flex: 0 0 auto;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    padding: 0;
    border: 0.5px solid var(--hairline);
    border-radius: 7px;
    background: var(--control);
    color: var(--ink-2);
    box-shadow: var(--control-highlight);
    cursor: pointer;
  }

  .back:hover {
    color: var(--ink);
    border-color: var(--hairline-strong);
  }

  .back:focus-visible {
    outline: 2px solid color-mix(in srgb, var(--accent) 55%, transparent);
    outline-offset: 1px;
  }

  .back svg {
    width: 14px;
    height: 14px;
    display: block;
  }

  .crumb {
    font-size: 11.5px;
    color: var(--ink-3);
    white-space: nowrap;
  }

  .sep {
    font-size: 11px;
    color: var(--ink-3);
  }

  h1 {
    margin: 0;
    font-size: 14px;
    font-weight: 650;
    line-height: 1.25;
    white-space: nowrap;
  }

  .sub {
    margin-left: auto;
    font-size: 11px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .body {
    flex: 1 1 auto;
    min-height: 0;
    overflow-y: auto;
    overflow-x: hidden;
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding-right: 2px;
  }

  .body::-webkit-scrollbar { width: 4px; }
  .body::-webkit-scrollbar-thumb { border-radius: 4px; background: color-mix(in srgb, var(--ink-3) 35%, transparent); }
</style>
