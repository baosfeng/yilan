<script lang="ts">
  import type { ClipStack } from "./types";

  let { stack, onclear }: { stack: ClipStack; onclear: () => void } = $props();
</script>

<!-- 点击整条清空栈；队首高亮，序号即 stack_position。 -->
<button
  type="button"
  class="stackbar"
  onclick={onclear}
  title="点击清空粘贴栈"
  aria-label={`粘贴栈共 ${stack.total} 条，点击清空`}
>
  <span class="label">Paste Stack</span>
  <span class="seq">
    {#each stack.ordered_ids as id, index (id)}
      <span class="dot" class:head={index === 0}>{index + 1}</span>
    {/each}
  </span>
  <span class="progress">队首 1 / {stack.total}</span>
  <span class="clear">点击清空</span>
</button>

<style>
  .stackbar {
    flex: 0 0 auto;
    width: 100%;
    height: 24px;
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 0 14px;
    border: 0;
    border-top: 1px solid var(--line);
    background: color-mix(in srgb, var(--amber) 7%, transparent);
    color: var(--ink-2);
    font: inherit;
    font-size: 10px;
    cursor: pointer;
    text-align: left;
  }

  .stackbar:hover { background: color-mix(in srgb, var(--amber) 13%, transparent); }

  .stackbar:focus-visible {
    outline: 2px solid color-mix(in srgb, var(--amber) 55%, transparent);
    outline-offset: -2px;
  }

  .label {
    font-weight: 600;
    color: color-mix(in srgb, var(--amber) 78%, var(--ink));
    letter-spacing: 0.01em;
  }

  .seq { display: inline-flex; align-items: center; gap: 3px; }

  .dot {
    min-width: 13px;
    height: 13px;
    padding: 0 3px;
    border-radius: 999px;
    background: rgba(15, 23, 42, 0.07);
    font-size: 9px;
    line-height: 13px;
    text-align: center;
    font-variant-numeric: tabular-nums;
  }

  .dot.head {
    background: color-mix(in srgb, var(--amber) 24%, transparent);
    color: color-mix(in srgb, var(--amber) 72%, var(--ink));
    font-weight: 600;
  }

  .progress { color: var(--ink-3); font-variant-numeric: tabular-nums; }
  .clear { margin-left: auto; color: var(--ink-3); }
  .stackbar:hover .clear { color: var(--red); }
</style>
