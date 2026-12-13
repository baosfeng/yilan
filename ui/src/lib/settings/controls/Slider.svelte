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
  .slider { display: inline-flex; align-items: center; gap: 8px; height: 22px; }
  input[type="range"] { appearance: none; height: 4px; border-radius: 2px; background: color-mix(in srgb, var(--ink-3) 30%, transparent); accent-color: var(--blue); cursor: pointer; }
  input[type="range"]::-webkit-slider-thumb { appearance: none; width: 13px; height: 13px; border-radius: 50%; background: var(--card); border: 1px solid color-mix(in srgb, var(--ink-3) 55%, transparent); box-shadow: 0 1px 2px rgba(15, 23, 42, 0.18); }
  input[type="range"]:focus-visible { outline: 2px solid color-mix(in srgb, var(--blue) 55%, transparent); outline-offset: 3px; }
  .num { min-width: 38px; font-size: 11.5px; font-variant-numeric: tabular-nums; color: var(--ink-2); text-align: right; }
  .slider.disabled { opacity: 0.5; }
</style>
