<script lang="ts">
  /// 卡片：圆角 9 / 描边 0.5 / 卡内边距 10·6 / 卡头 11.5 粗 + 10.5 等宽 meta。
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
    background: var(--set-card);
    border: 1px solid var(--set-card-border);
    border-radius: 9px;
    box-shadow: inset 0 1px 0 var(--set-card-highlight), 0 1px 2px rgba(15, 23, 42, 0.04);
    overflow: hidden;
  }

  .card.danger { border-color: color-mix(in srgb, var(--red) 28%, var(--set-card-border)); }

  header {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 30px;
    padding: 0 10px;
    border-bottom: 1px solid var(--set-row-line);
  }

  .title { font-size: 11.5px; font-weight: 600; color: var(--ink-2); }
  .meta { font-size: 10.5px; font-family: ui-monospace, SFMono-Regular, Menlo, monospace; color: var(--ink-3); }
  .spring { flex: 1 1 auto; }
  .body { padding: 0; }
</style>
