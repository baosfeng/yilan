<script lang="ts">
  /// 滑块：音量 / JPEG 质量 / 贴图透明度。右侧数值等宽，方便对齐扫读。
  let {
    value,
    onchange,
    min = 0,
    max = 1,
    step = 0.01,
    format = (v: number) => String(v),
    label = "",
    disabled = false,
    width = 150,
  }: {
    value: number;
    onchange: (value: number) => void;
    min?: number;
    max?: number;
    step?: number;
    format?: (value: number) => string;
    label?: string;
    disabled?: boolean;
    width?: number;
  } = $props();
</script>

<div class="slider" class:disabled>
  <input
    type="range"
    aria-label={label}
    style:width={`${width}px`}
    {min}
    {max}
    {step}
    {value}
    {disabled}
    oninput={(event) => onchange(Number((event.currentTarget as HTMLInputElement).value))}
  />
  <span class="num">{format(value)}</span>
</div>

<style>
  .slider { display: inline-flex; align-items: center; gap: 8px; height: 28px; }
  input[type="range"] { appearance: none; height: 4px; border-radius: 2px; background: var(--fill-2); accent-color: var(--accent); cursor: pointer; }
  input[type="range"]::-webkit-slider-thumb { appearance: none; width: 14px; height: 14px; border-radius: 50%; background: var(--on-accent); border: 0.5px solid var(--hairline-strong); box-shadow: 0 1px 2px rgba(0, 0, 0, 0.2); }
  input[type="range"]:focus-visible { outline: 2px solid color-mix(in srgb, var(--accent) 62%, transparent); outline-offset: 3px; }
  .num { min-width: 36px; font-size: 12px; font-variant-numeric: tabular-nums; color: var(--ink-2); text-align: right; }
  .slider.disabled { opacity: 0.5; }
</style>
