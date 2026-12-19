<script lang="ts">
  /// 分段控件（契约 §8.4）：macOS 分段——--fill 槽 + --control 选中 pill + 阴影 + 12px 字，高 28。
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
    height: 28px;
    border-radius: 8px;
    background: var(--fill);
    box-shadow: inset 0 0 0 0.5px var(--hairline);
  }

  button {
    appearance: none;
    border: 0;
    background: transparent;
    color: var(--ink-2);
    font: inherit;
    font-size: 12px;
    line-height: 1;
    height: 100%;
    padding: 0 10px;
    border-radius: 6px;
    cursor: pointer;
    white-space: nowrap;
    transition: color var(--dur-fast) var(--ease), background var(--dur-fast) var(--ease);
  }

  button:hover:not(.active) { color: var(--ink); }
  button.active {
    background: var(--control);
    color: var(--ink);
    font-weight: 600;
    box-shadow: var(--shadow-control), inset 0 0.5px 0 var(--control-highlight);
  }
  button:focus-visible { outline: 2px solid color-mix(in srgb, var(--accent) 62%, transparent); outline-offset: 1px; }
  .seg.disabled { opacity: 0.45; }
  button:disabled { cursor: default; }
</style>
