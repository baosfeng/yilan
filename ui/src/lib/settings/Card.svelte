<script lang="ts">
  /// 卡片：inset grouped（--card + hairline + 圆角 12）/ 卡头 12.5 粗 + 11 等宽 meta。
  import type { Snippet } from "svelte";

  let {
    title = "",
    meta = "",
    action,
    tone = "",
    children,
  }: {
    title?: string;
    meta?: string;
    action?: Snippet;
    tone?: "danger" | "";
    children: Snippet;
  } = $props();
</script>

<section class="card" class:danger={tone === "danger"}>
  {#if title || action}
    <header>
      <span class="title">{title}</span>
      {#if meta}<span class="meta">{meta}</span>{/if}
      <span class="spring"></span>
      {#if action}{@render action()}{/if}
    </header>
  {/if}
  <div class="body">{@render children()}</div>
</section>

<style>
  .card {
    background: var(--card);
    border: 1px solid var(--hairline);
    border-radius: var(--r-card);
    box-shadow: inset 0 0.5px 0 var(--card-highlight);
    overflow: hidden;
  }

  .card.danger { border-color: color-mix(in srgb, var(--danger) 32%, var(--hairline)); }

  header {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 34px;
    padding: 0 12px;
    border-bottom: 1px solid var(--hairline);
  }

  .title { font-size: 12.5px; font-weight: 600; letter-spacing: 0.01em; color: var(--ink-2); }
  .meta { font-size: 11px; font-family: var(--font-mono); font-variant-numeric: tabular-nums; color: var(--ink-3); }
  .spring { flex: 1 1 auto; }
  .body { padding: 0; }
</style>
