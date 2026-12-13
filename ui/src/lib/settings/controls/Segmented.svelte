<script lang="ts">
  /// 分段控件（契约 §8.4）：控件高 22，选中 pill 走 --card + 阴影。
  export interface SegmentOption { id: string; label: string }

  let {
    options,
    value,
    onchange,
    label = "",
    disabled = false,
  }: {
    options: SegmentOption[];
    value: string;
    onchange: (id: string) => void;
    label?: string;
    disabled?: boolean;
  } = $props();
</script>

<div class="seg" class:disabled role="tablist" aria-label={label}>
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
    height: 22px;
    border-radius: 7px;
    background: color-mix(in srgb, var(--ink-3) 14%, transparent);
  }

  button {
    appearance: none;
    border: 0;
    background: transparent;
    color: var(--ink-2);
    font: inherit;
    font-size: 11px;
    line-height: 1;
    height: 100%;
    padding: 0 9px;
    border-radius: 5px;
    cursor: pointer;
    white-space: nowrap;
  }

  button:hover:not(.active) { color: var(--ink); }
  button.active { background: var(--card); color: var(--ink); font-weight: 600; box-shadow: 0 1px 2px rgba(15, 23, 42, 0.12); }
  button:focus-visible { outline: 2px solid color-mix(in srgb, var(--blue) 55%, transparent); outline-offset: 1px; }
  .seg.disabled { opacity: 0.45; }
  button:disabled { cursor: default; }
</style>
