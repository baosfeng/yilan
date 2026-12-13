<script lang="ts">
  import type { Snippet } from "svelte";

  let {
    title,
    accent = "blue",
    right,
    children,
  }: {
    title: string;
    accent?: "blue" | "cyan" | "green" | "violet" | "amber" | "red";
    right?: Snippet;
    children: Snippet;
  } = $props();
</script>

<section class="card">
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
    padding: 8px 12px 10px;
    margin-bottom: 7px;
  }

  .card-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-bottom: 5px;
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
