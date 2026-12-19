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
    height: 28px;
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0 8px 2px;
    padding: 0 10px;
    border: 1px solid color-mix(in srgb, var(--warning) 20%, var(--hairline));
    border-radius: 9px;
    background: color-mix(in srgb, var(--warning-fill) 9%, var(--raised));
    color: var(--ink-2);
    font: inherit;
    font-size: 11.5px;
    cursor: pointer;
    text-align: left;
    transition: background var(--dur-fast) var(--ease);
  }

  .stackbar:hover { background: color-mix(in srgb, var(--warning-fill) 15%, var(--raised)); }

  .stackbar:focus-visible {
    outline: 2px solid color-mix(in srgb, var(--warning) 55%, transparent);
    outline-offset: 1px;
  }

  .label {
    font-weight: 600;
    color: var(--warning);
    letter-spacing: 0.01em;
    white-space: nowrap;
  }

  .seq { display: inline-flex; align-items: center; gap: 3px; }

  .dot {
    min-width: 17px;
    height: 17px;
    padding: 0 4px;
    border-radius: 999px;
    background: var(--fill);
    font-size: 11px;
    line-height: 17px;
    text-align: center;
    font-variant-numeric: tabular-nums;
  }

  .dot.head {
    background: color-mix(in srgb, var(--warning-fill) 26%, transparent);
    color: var(--warning);
    font-weight: 600;
  }

  .progress { color: var(--ink-3); font-variant-numeric: tabular-nums; white-space: nowrap; }
  .clear { margin-left: auto; color: var(--ink-3); white-space: nowrap; }
  .stackbar:hover .clear { color: var(--danger); }
</style>
