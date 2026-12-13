<script lang="ts">
  /// 开关：34×20，行高 34 内居中；aria-checked 与键盘空格由原生 button 提供。
  let {
    checked,
    onchange,
    disabled = false,
    label = "",
  }: { checked: boolean; onchange: (value: boolean) => void; disabled?: boolean; label?: string } = $props();
</script>

<button
  type="button"
  role="switch"
  aria-checked={checked}
  aria-label={label}
  class="switch"
  class:on={checked}
  {disabled}
  onclick={() => onchange(!checked)}
>
  <span class="knob"></span>
</button>

<style>
  .switch {
    appearance: none;
    width: 34px;
    height: 20px;
    padding: 2px;
    border: 0;
    border-radius: 10px;
    background: color-mix(in srgb, var(--ink-3) 45%, transparent);
    display: inline-flex;
    align-items: center;
    cursor: pointer;
    transition: background 0.14s ease;
  }

  .switch.on { background: var(--blue); }

  .knob {
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: var(--on-accent);
    box-shadow: 0 1px 2px rgba(15, 23, 42, 0.25);
    transition: transform 0.14s ease;
  }

  .switch.on .knob { transform: translateX(14px); }
  .switch:disabled { opacity: 0.42; cursor: default; }
  .switch:focus-visible { outline: 2px solid color-mix(in srgb, var(--blue) 55%, transparent); outline-offset: 2px; }
</style>
