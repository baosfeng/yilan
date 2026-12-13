<script lang="ts">
  /// 分段控件：范围 / 屏切换 / 维度 / 图表开关共用。段内文字水平居中，选中 pill 有底色。
  export interface SegmentOption {
    id: string;
    label: string;
  }

  let {
    options,
    value,
    onchange,
    ariaLabel = "",
    compact = false,
    disabled = false,
  }: {
    options: SegmentOption[];
    value: string;
    onchange: (id: string) => void;
    ariaLabel?: string;
    compact?: boolean;
    disabled?: boolean;
  } = $props();
</script>

<div class="seg" class:compact role="tablist" aria-label={ariaLabel} class:disabled>
  {#each options as option (option.id)}
    <button
      type="button"
      role="tab"
      aria-selected={value === option.id}
      class:active={value === option.id}
      {disabled}
      onclick={() => onchange(option.id)}
    >{option.label}</button>
  {/each}
</div>

<style>
  .seg {
    display: inline-flex;
    align-items: center;
    gap: 1px;
    padding: 2px;
    height: 26px;
    border-radius: 8px;
    background: color-mix(in srgb, var(--ink-3) 12%, transparent);
  }

  .seg.compact {
    height: 20px;
    padding: 1px;
    border-radius: 6px;
  }

  button {
    appearance: none;
    border: 0;
    background: transparent;
    color: var(--ink-2);
    font: inherit;
    font-size: 10.5px;
    line-height: 1;
    height: 100%;
    padding: 0 9px;
    border-radius: 6px;
    cursor: pointer;
    white-space: nowrap;
  }

  .compact button {
    font-size: 9.5px;
    padding: 0 7px;
  }

  button:hover:not(.active) {
    color: var(--ink);
    background: color-mix(in srgb, var(--card) 55%, transparent);
  }

  button.active {
    background: var(--card);
    color: var(--ink);
    font-weight: 600;
    box-shadow: 0 1px 2px color-mix(in srgb, var(--ink) 12%, transparent);
  }

  button:focus-visible {
    outline: 2px solid color-mix(in srgb, var(--blue) 55%, transparent);
    outline-offset: 1px;
  }

  .seg.disabled {
    opacity: 0.45;
  }

  button:disabled {
    cursor: default;
  }
</style>
