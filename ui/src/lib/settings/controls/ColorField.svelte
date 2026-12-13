<script lang="ts">
  /// 颜色选择：系统取色器 + 十六进制值 + 常用预设（标注默认色用）。
  let {
    value,
    onchange,
    presets = ["#ef4444", "#f59e0b", "#10b981", "#2f6bff", "#8b5cf6", "#0f172a"],
    label = "颜色",
  }: { value: string; onchange: (value: string) => void; presets?: string[]; label?: string } = $props();
</script>

<div class="color">
  <label class="picker" style:background={value} title={label}>
    <input type="color" {value} aria-label={label} oninput={(event) => onchange((event.currentTarget as HTMLInputElement).value)} />
  </label>
  <code>{value.toUpperCase()}</code>
  <div class="presets">
    {#each presets as preset (preset)}
      <button
        type="button"
        class="dot"
        class:active={preset.toLowerCase() === value.toLowerCase()}
        style:background={preset}
        aria-label={preset}
        onclick={() => onchange(preset)}
      ></button>
    {/each}
  </div>
</div>

<style>
  .color { display: inline-flex; align-items: center; gap: 7px; height: 22px; }

  .picker {
    position: relative;
    width: 22px;
    height: 22px;
    border-radius: 6px;
    border: 1px solid var(--set-card-border);
    cursor: pointer;
    overflow: hidden;
  }

  .picker input { position: absolute; inset: 0; opacity: 0; cursor: pointer; border: 0; padding: 0; }
  code { font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-size: 11px; color: var(--ink-2); }
  .presets { display: inline-flex; gap: 4px; }

  .dot {
    width: 13px;
    height: 13px;
    padding: 0;
    border-radius: 50%;
    border: 1px solid color-mix(in srgb, var(--ink) 18%, transparent);
    cursor: pointer;
  }

  .dot.active { box-shadow: 0 0 0 2px var(--set-card), 0 0 0 3px var(--blue); }
</style>
