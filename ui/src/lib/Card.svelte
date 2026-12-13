<script lang="ts">
  import type { Snippet } from "svelte";

  let {
    title,
    accent = "blue",
    right,
    onclick,
    children,
  }: {
    title: string;
    accent?: "blue" | "cyan" | "green" | "violet" | "amber" | "red";
    right?: Snippet;
    /// 传了就是可点卡片（进二级详情页）：键盘 Enter / Space 等价点击。
    onclick?: () => void;
    children: Snippet;
  } = $props();

  const clickable = $derived(typeof onclick === "function");

  function onkeydown(event: KeyboardEvent) {
    if (!onclick) return;
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      onclick();
    }
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex（role 随 onclick 动态切换，这里是可点卡片） -->
<section
  class="card"
  class:clickable
  role={clickable ? "button" : undefined}
  tabindex={clickable ? 0 : undefined}
  aria-label={clickable ? `${title}，打开详情` : undefined}
  onclick={() => onclick?.()}
  onkeydown={onkeydown}
>
  <div class="card-head">
    <span class="card-title"><i class="dot {accent}"></i>{title}</span>
    {#if right}<span class="card-right">{@render right()}</span>{/if}
  </div>
  {@render children()}
</section>

<style>
  .card {
    background: var(--card);
    border: 1px solid var(--line);
    border-radius: 12px;
    padding: 7px 12px 8px;
    margin-bottom: 6px;
  }

  .card.clickable {
    cursor: pointer;
    transition: border-color 0.15s ease, box-shadow 0.15s ease;
  }

  .card.clickable:hover {
    border-color: color-mix(in srgb, var(--blue) 28%, var(--line));
    box-shadow: 0 2px 8px rgba(15, 23, 42, 0.06);
  }

  .card.clickable:focus-visible {
    outline: 2px solid color-mix(in srgb, var(--blue) 55%, transparent);
    outline-offset: 1px;
  }

  .card-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-bottom: 4px;
  }

  .card-title {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    font-weight: 600;
  }

  .card-right {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }

  .dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    display: inline-block;
    background: var(--ink-3);
  }

  .dot.blue { background: var(--blue); }
  .dot.cyan { background: var(--cyan); }
  .dot.green { background: var(--green); }
  .dot.violet { background: var(--violet); }
  .dot.amber { background: var(--amber); }
  .dot.red { background: var(--red); }
</style>
