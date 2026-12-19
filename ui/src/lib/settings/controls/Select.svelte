<script lang="ts">
  /// 下拉：原生 select 保键盘与输入法（契约 §8.4「用系统控件」），外观只改高度与配色。
  export interface SelectOption { id: string; title: string }

  let {
    value,
    options,
    onchange,
    label = "",
    disabled = false,
    width = 96,
  }: {
    value: string;
    options: SelectOption[];
    onchange: (id: string) => void;
    label?: string;
    disabled?: boolean;
    width?: number;
  } = $props();
</script>

<div class="wrap" class:disabled style:width={`${width}px`}>
  <select
    aria-label={label}
    {disabled}
    {value}
    onchange={(event) => onchange((event.currentTarget as HTMLSelectElement).value)}
  >
    {#each options as option (option.id)}
      <option value={option.id}>{option.title}</option>
    {/each}
  </select>
  <span class="chev" aria-hidden="true">
    <svg width="10" height="10" viewBox="0 0 10 10" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round">
      <path d="M2 3.8 5 6.8 8 3.8" />
    </svg>
  </span>
</div>

<style>
  .wrap {
    position: relative;
    height: 28px;
    flex: 0 0 auto;
  }

  select {
    appearance: none;
    width: 100%;
    height: 28px;
    padding: 0 24px 0 9px;
    border: 1px solid var(--hairline);
    border-radius: var(--r-control);
    background: var(--control);
    box-shadow: var(--control-highlight);
    color: var(--ink);
    font: inherit;
    font-size: 12px;
    text-overflow: ellipsis;
    cursor: pointer;
    transition: border-color var(--dur-fast) var(--ease);
  }

  select:hover:not(:disabled) { border-color: var(--hairline-strong); }
  select:focus-visible { outline: 2px solid color-mix(in srgb, var(--accent) 62%, transparent); outline-offset: 1px; }
  select:disabled { opacity: 0.45; cursor: default; }
  .chev { position: absolute; right: 7px; top: 50%; transform: translateY(-50%); display: inline-flex; color: var(--ink-3); pointer-events: none; }
  .wrap.disabled .chev { opacity: 0.4; }
</style>
