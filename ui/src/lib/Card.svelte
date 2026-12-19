<script lang="ts">
  import type { Snippet } from "svelte";

  let {
    title,
    accent = "blue",
    right,
    onclick,
    selected = false,
    ariaLabel,
    children,
  }: {
    title: string;
    accent?: "blue" | "cyan" | "green" | "violet" | "amber" | "red";
    right?: Snippet;
    /// 传了就是可点卡片（进二级详情页）：键盘 Enter / Space 等价点击。
    onclick?: () => void;
    /// 选中态：列表类页面由外部维护，默认关闭，不影响既有卡片。
    selected?: boolean;
    /// 可访问名称，默认「<标题>，打开详情」。
    ariaLabel?: string;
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
  class:selected
  role={clickable ? "button" : undefined}
  tabindex={clickable ? 0 : undefined}
  aria-label={clickable ? (ariaLabel ?? `${title}，打开详情`) : undefined}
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
    border: 1px solid var(--hairline);
    border-radius: var(--r-card);
    padding: 8px 12px 8px;
    margin-bottom: 8px;
    box-shadow: inset 0 0.5px 0 var(--card-highlight);
  }

  .card.clickable {
    cursor: pointer;
    transition:
      border-color var(--dur-fast) var(--ease),
      background-color var(--dur-fast) var(--ease),
      box-shadow var(--dur-fast) var(--ease);
  }

  .card.clickable:hover {
    border-color: color-mix(in srgb, var(--accent) 34%, var(--hairline));
    background: color-mix(in srgb, var(--ink) 2.5%, var(--card));
  }

  .card.selected {
    border-color: color-mix(in srgb, var(--accent) 55%, var(--hairline));
    background: color-mix(in srgb, var(--accent) 8%, var(--card));
    box-shadow: 0 0 0 1px color-mix(in srgb, var(--accent) 24%, transparent);
  }

  .card.clickable:focus-visible {
    outline: 2px solid color-mix(in srgb, var(--accent) 55%, transparent);
    outline-offset: 1px;
  }

  .card-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 8px;
    min-height: 16px;
    margin-bottom: 3px;
  }

  .card-title {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12.5px;
    font-weight: 600;
    line-height: 1.25;
    letter-spacing: -0.005em;
    color: var(--ink);
    white-space: nowrap;
  }

  .card-right {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    flex: 1 1 auto;
    justify-content: flex-end;
    min-width: 0;
  }

  .dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    display: inline-block;
    flex: 0 0 auto;
    background: var(--ink-3);
  }

  .dot.blue { background: var(--accent); }
  .dot.cyan { background: var(--teal-fill); }
  .dot.green { background: var(--success-fill); }
  .dot.violet { background: var(--purple-fill); }
  .dot.amber { background: var(--warning-fill); }
  .dot.red { background: var(--danger-fill); }
</style>
