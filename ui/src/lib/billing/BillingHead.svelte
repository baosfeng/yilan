<script lang="ts">
  /// 额度页页头：标题 + 最近刷新 + 管理入口 + 刷新（28pt）。
  import Icon from "./Icon.svelte";

  let {
    generated,
    paused,
    refreshing,
    onmanage,
    onrefresh,
  }: {
    generated: string;
    paused: boolean;
    refreshing: boolean;
    onmanage: () => void;
    onrefresh: () => void;
  } = $props();
</script>

<header class="head" data-testid="billing-head">
  <h1>额度</h1>
  <span class="stamp">最近刷新 {generated}</span>
  {#if paused}<span class="paused">已暂停</span>{/if}
  <div class="head-actions">
    <button type="button" class="manage" onclick={onmanage} data-testid="billing-manage">
      <Icon name="gear" size={12} /><span>管理</span>
    </button>
    <button
      type="button"
      class="refresh"
      class:spinning={refreshing}
      aria-label="刷新额度"
      title="刷新额度（force）"
      onclick={onrefresh}
      data-testid="billing-refresh"
    >
      <Icon name="refresh" size={13} />
    </button>
  </div>
</header>

<style>
  .head {
    flex: 0 0 28px;
    display: flex;
    align-items: center;
    gap: 5px;
    min-width: 0;
  }

  h1 {
    margin: 0;
    font-size: 14.5px;
    font-weight: 700;
    letter-spacing: -0.01em;
    line-height: 1.2;
  }

  .stamp {
    font-size: 11px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .paused {
    font-size: 11px;
    line-height: 1.4;
    padding: 1px 6px;
    border-radius: 5px;
    background: var(--warning-tint);
    color: var(--warning);
    white-space: nowrap;
  }

  .head-actions {
    margin-left: auto;
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .manage {
    appearance: none;
    font: inherit;
    font-size: 11px;
    font-weight: 500;
    height: 24px;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 0 8px;
    border: 0.5px solid var(--hairline);
    border-radius: var(--r-control);
    background: var(--control);
    color: var(--ink-2);
    box-shadow: var(--control-highlight);
    cursor: pointer;
  }

  .manage:hover {
    color: var(--ink);
    border-color: var(--hairline-strong);
  }

  .refresh {
    width: 24px;
    height: 24px;
    padding: 0;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border: 0.5px solid var(--hairline);
    border-radius: var(--r-control);
    background: var(--control);
    color: var(--ink-2);
    box-shadow: var(--control-highlight);
    cursor: pointer;
  }

  .refresh:hover {
    color: var(--ink);
    border-color: var(--hairline-strong);
  }

  .refresh.spinning :global(svg) {
    animation: spin 700ms linear infinite;
  }

  @keyframes spin {
    to { transform: rotate(360deg); }
  }

  .manage:focus-visible,
  .refresh:focus-visible {
    outline: 2px solid color-mix(in srgb, var(--accent) 55%, transparent);
    outline-offset: 1px;
  }
</style>
