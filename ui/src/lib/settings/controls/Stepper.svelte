<script lang="ts">
  /// 数字步进：− / 输入框 / +，提交时按 min/max 夹紧（归一规则在 core，UI 只防手滑）。
  let {
    value,
    onchange,
    min = 0,
    max = 9999,
    step = 1,
    decimals = 0,
    suffix = "",
    label = "",
    width = 52,
    disabled = false,
  }: {
    value: number;
    onchange: (value: number) => void;
    min?: number;
    max?: number;
    step?: number;
    decimals?: number;
    suffix?: string;
    label?: string;
    width?: number;
    disabled?: boolean;
  } = $props();

  const clamp = (input: number) => Number(Math.min(max, Math.max(min, input)).toFixed(decimals));

  function bump(delta: number) {
    if (disabled) return;
    onchange(clamp(value + delta * step));
  }

  function commit(event: Event) {
    const raw = Number((event.currentTarget as HTMLInputElement).value);
    onchange(Number.isFinite(raw) ? clamp(raw) : value);
  }
</script>

<div class="stepper" class:disabled>
  <button type="button" aria-label="减少" disabled={disabled || value <= min} onclick={() => bump(-1)}>−</button>
  <label class="field">
    <input
      type="text"
      inputmode="decimal"
      aria-label={label}
      style:width={`${width}px`}
      value={value.toFixed(decimals)}
      {disabled}
      onchange={commit}
      onkeydown={(event) => { if (event.key === "Enter") (event.currentTarget as HTMLInputElement).blur(); }}
    />
    {#if suffix}<span class="suffix">{suffix}</span>{/if}
  </label>
  <button type="button" aria-label="增加" disabled={disabled || value >= max} onclick={() => bump(1)}>+</button>
</div>

<style>
  .stepper {
    display: inline-flex;
    align-items: center;
    height: 28px;
    border: 1px solid var(--hairline);
    border-radius: var(--r-control);
    background: var(--control);
    box-shadow: var(--control-highlight);
    overflow: hidden;
  }

  button {
    appearance: none;
    border: 0;
    background: transparent;
    color: var(--ink-2);
    width: 24px;
    height: 100%;
    font-size: 14px;
    line-height: 1;
    cursor: pointer;
  }

  button:hover:not(:disabled) { background: color-mix(in srgb, var(--ink) 7%, transparent); color: var(--ink); }
  button:disabled { opacity: 0.35; cursor: default; }

  .field { display: inline-flex; align-items: center; gap: 3px; padding-right: 8px; }

  input {
    appearance: none;
    border: 0;
    background: transparent;
    color: var(--ink);
    font: inherit;
    font-size: 12px;
    font-variant-numeric: tabular-nums;
    text-align: right;
    padding: 0;
  }

  input:focus { outline: none; box-shadow: inset 0 -1px 0 var(--accent); }
  .suffix { font-size: 11px; color: var(--ink-3); }
  .stepper.disabled { opacity: 0.5; }
</style>
