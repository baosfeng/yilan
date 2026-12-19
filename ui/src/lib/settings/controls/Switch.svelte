<script lang="ts">
  /// 开关：命中区 38×28，轨道 34×20，钮 16（macOS 绿色胶囊：关 --fill-2 / 开 --success-fill，白钮带阴影）。
  /// aria-checked 与键盘空格由原生 button 提供。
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
    position: relative;
    appearance: none;
    flex: 0 0 auto;
    width: 38px;
    height: 28px;
    padding: 0;
    border: 0;
    border-radius: var(--r-control);
    background: transparent;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
  }

  .switch::before {
    content: "";
    position: absolute;
    left: 2px;
    top: 4px;
    width: 34px;
    height: 20px;
    border-radius: var(--r-pill);
    background: var(--fill-2);
    box-shadow: inset 0 0 0 0.5px var(--hairline);
    transition: background var(--dur-fast) var(--ease);
  }

  .switch.on::before {
    background: var(--success-fill);
    box-shadow: inset 0 0 0 0.5px color-mix(in srgb, var(--success) 30%, transparent);
  }

  .knob {
    position: absolute;
    left: 4px;
    top: 6px;
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: var(--on-accent);
    box-shadow: 0 1px 2px rgba(0, 0, 0, 0.25), 0 0 0 0.5px rgba(0, 0, 0, 0.05);
    transition: transform var(--dur-fast) var(--ease);
  }

  .switch.on .knob { transform: translateX(14px); }
  .switch:disabled { opacity: 0.42; cursor: default; }
  .switch:focus-visible { outline: 2px solid color-mix(in srgb, var(--accent) 62%, transparent); outline-offset: 2px; }
</style>
