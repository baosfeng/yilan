<script lang="ts">
  /// 页头：17 粗标题 + 11.5 说明 + 状态胶囊槽（契约 §1）。
  import type { Snippet } from "svelte";

  let {
    title,
    subtitle,
    pill,
  }: { title: string; subtitle: string; pill?: Snippet } = $props();
</script>

<header class="page-head">
  <div class="text">
    <h1>{title}</h1>
    <p>{subtitle}</p>
  </div>
  {#if pill}<div class="pill-slot">{@render pill()}</div>{/if}
</header>

<style>
  .page-head {
    display: flex;
    align-items: flex-start;
    gap: 12px;
    padding: 2px 0 16px;
  }

  .text { flex: 1 1 auto; min-width: 0; }
  h1 { margin: 0; font-size: 20px; font-weight: 700; letter-spacing: -0.02em; line-height: 1.25; color: var(--ink); }
  p { margin: 4px 0 0; font-size: 12px; color: var(--ink-2); line-height: 1.45; }
  .pill-slot { flex: 0 0 auto; padding-top: 2px; }
</style>
