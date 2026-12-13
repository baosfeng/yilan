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
      <Icon name="gear" size={11} /><span>管理</span>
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
      <Icon name="refresh" size={12} />
    </button>
  </div>
</header>

<style>
  .head {
    flex: 0 0 28px;
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }

  h1 {
    margin: 0;
    font-size: 14px;
    font-weight: 650;
  }

  .stamp {
    font-size: 9px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .paused {
    font-size: 8.5px;
    padding: 0 5px;
    border-radius: 3px;
    background: color-mix(in srgb, var(--amber) 16%, transparent);
    color: color-mix(in srgb, var(--amber) 78%, var(--ink));
  }

  .head-actions {
    margin-left: auto;
    display: flex;
    align-items: center;
    gap: 5px;
  }

  .manage {
    appearance: none;
    font: inherit;
    font-size: 9px;
    height: 22px;
    display: inline-flex;
    align-items: center;
    gap: 3px;
    padding: 0 7px;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--card);
    color: var(--ink-2);
    cursor: pointer;
  }

  .manage:hover {
    color: var(--blue);
    border-color: color-mix(in srgb, var(--blue) 32%, var(--line));
  }

  .refresh {
    width: 22px;
    height: 22px;
    padding: 0;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--card);
    color: var(--ink-2);
    cursor: pointer;
  }

  .refresh:hover {
    color: var(--blue);
    border-color: color-mix(in srgb, var(--blue) 32%, var(--line));
  }

  .refresh.spinning :global(svg) {
    animation: spin 700ms linear infinite;
  }

  @keyframes spin {
    to { transform: rotate(360deg); }
  }

  .manage:focus-visible,
  .refresh:focus-visible {
    outline: 2px solid color-mix(in srgb, var(--blue) 55%, transparent);
    outline-offset: 1px;
  }
</style>
