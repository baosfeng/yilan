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
  <span class="chev" aria-hidden="true">⌄</span>
</div>

<style>
  .wrap {
    position: relative;
    height: 22px;
    flex: 0 0 auto;
  }

  select {
    appearance: none;
    width: 100%;
    height: 22px;
    padding: 0 18px 0 7px;
    border: 1px solid var(--set-card-border);
    border-radius: 6px;
    background: var(--set-card);
    color: var(--ink);
    font: inherit;
    font-size: 11.5px;
    text-overflow: ellipsis;
    cursor: pointer;
  }

  select:focus-visible { outline: 2px solid color-mix(in srgb, var(--blue) 55%, transparent); outline-offset: 1px; }
  select:disabled { opacity: 0.45; cursor: default; }
  .chev { position: absolute; right: 5px; top: 50%; transform: translateY(-54%); font-size: 10px; color: var(--ink-3); pointer-events: none; }
  .wrap.disabled .chev { opacity: 0.4; }
</style>
