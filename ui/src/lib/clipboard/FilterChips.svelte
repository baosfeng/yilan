<script lang="ts">
  import type { ClipFilter } from "./types";

  let {
    value,
    count,
    onchange,
  }: { value: ClipFilter; count: number; onchange: (next: ClipFilter) => void } = $props();

  /// 与契约对齐：all/text/image/file；收藏是前端在结果上的附加过滤。
  const CHIPS: { id: ClipFilter; label: string }[] = [
    { id: "all", label: "全部" },
    { id: "text", label: "文本" },
    { id: "image", label: "图片" },
    { id: "file", label: "文件" },
    { id: "pinned", label: "收藏" },
  ];
</script>

<div class="chips" role="tablist" aria-label="剪贴板类型过滤">
  {#each CHIPS as chip (chip.id)}
    <button
      type="button"
      class="chip"
      class:active={value === chip.id}
      role="tab"
      aria-selected={value === chip.id}
      onclick={() => onchange(chip.id)}
    >{chip.label}</button>
  {/each}
  <span class="hits">{count} 条</span>
</div>

<style>
  .chips {
    flex: 0 0 auto;
    display: flex;
    align-items: center;
    gap: 5px;
    padding: 0 14px 6px;
  }

  .chip {
    appearance: none;
    border: 1px solid var(--line);
    background: var(--card);
    color: var(--ink-2);
    font: inherit;
    font-size: 11px;
    line-height: 16px;
    padding: 2px 9px;
    border-radius: 999px;
    cursor: pointer;
    transition: color 0.12s ease, border-color 0.12s ease, background 0.12s ease;
  }

  .chip:hover { border-color: color-mix(in srgb, var(--blue) 30%, var(--line)); color: var(--ink); }

  .chip.active {
    border-color: color-mix(in srgb, var(--blue) 45%, var(--line));
    background: color-mix(in srgb, var(--blue) 8%, var(--card));
    color: var(--blue);
    font-weight: 600;
  }

  .chip:focus-visible {
    outline: 2px solid color-mix(in srgb, var(--blue) 55%, transparent);
    outline-offset: 1px;
  }

  .hits {
    margin-left: auto;
    font-size: 10px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
</style>
