<script lang="ts">
  /// 有序多选（菜单栏指标 + 顺序）：勾选入列，↑↓ 调顺序，序号即展示位置。
  import Switch from "./Switch.svelte";

  let {
    options,
    value,
    onchange,
  }: { options: { id: string; label: string }[]; value: string[]; onchange: (value: string[]) => void } = $props();

  const position = $derived(new Map(value.map((id, index) => [id, index])));

  function toggle(id: string, next: boolean) {
    onchange(next ? [...value, id] : value.filter((item) => item !== id));
  }

  function move(id: string, delta: number) {
    const index = value.indexOf(id);
    const target = index + delta;
    if (index < 0 || target < 0 || target >= value.length) return;
    const next = [...value];
    next[index] = value[target];
    next[target] = id;
    onchange(next);
  }
</script>

<div class="ordered">
  {#each options as option (option.id)}
    {@const index = position.get(option.id)}
    <div class="item">
      <span class="index">{index === undefined ? "—" : index + 1}</span>
      <span class="label">{option.label}</span>
      <div class="order">
        <button type="button" aria-label="上移 {option.label}" disabled={index === undefined || index === 0} onclick={() => move(option.id, -1)}>↑</button>
        <button type="button" aria-label="下移 {option.label}" disabled={index === undefined || index === value.length - 1} onclick={() => move(option.id, 1)}>↓</button>
      </div>
      <Switch
        checked={index !== undefined}
        label={option.label}
        onchange={(next) => toggle(option.id, next)}
      />
    </div>
  {/each}
</div>

<style>
  .ordered { display: flex; flex-direction: column; }

  .item {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 32px;
    padding: 0 10px;
  }

  .item + :global(.item) { box-shadow: inset 0 1px 0 var(--set-row-line); }
  .index { width: 14px; font-size: 10.5px; font-variant-numeric: tabular-nums; color: var(--ink-3); text-align: right; }
  .label { flex: 1 1 auto; font-size: 12px; color: var(--ink); }
  .order { display: inline-flex; gap: 2px; }

  .order button {
    appearance: none;
    width: 20px;
    height: 20px;
    border: 1px solid var(--set-card-border);
    border-radius: 5px;
    background: var(--set-card);
    color: var(--ink-2);
    font-size: 10px;
    line-height: 1;
    cursor: pointer;
  }

  .order button:hover:not(:disabled) { color: var(--blue); border-color: color-mix(in srgb, var(--blue) 45%, transparent); }
  .order button:disabled { opacity: 0.35; cursor: default; }
</style>
