<script lang="ts">
  /// 面板页签图标（M17）：14pt 线性小图标，跟随当前文字色；选中时由 .tab.active 着强调色。
  let { id, size = 14 }: { id: string; size?: number } = $props();
</script>

<svg class="ic" width={size} height={size} viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
  {#if id === "network"}
    <path d="M1.6 8h2.9l1.7-4 3 8 1.7-4h3.5" />
  {:else if id === "clipboard"}
    <rect x="3.4" y="2.8" width="9.2" height="10.8" rx="2" />
    <path d="M6.2 2.6v-.4h3.6v.4M5.7 6.4h4.6M5.7 9.4h3.2" />
  {:else if id === "snip"}
    <path d="M4.6 1.8v9.6h9.6M1.8 4.6h9.6v9.6" />
  {:else if id === "billing"}
    <path d="M2.4 11.6a5.8 5.8 0 1 1 11.2 0" /><path d="M8 11.4l2.7-3.3" /><circle cx="8" cy="11.5" r=".6" fill="currentColor" stroke="none" />
  {:else if id === "token"}
    <rect x="2.4" y="8.6" width="2.8" height="4.8" rx=".7" /><rect x="6.6" y="5.4" width="2.8" height="8" rx=".7" /><rect x="10.8" y="2.4" width="2.8" height="11" rx=".7" />
  {:else if id === "system"}
    <rect x="1.8" y="2.6" width="12.4" height="8.4" rx="1.8" /><path d="M5.2 13.4h5.6M8 11v2.4" />
  {/if}
</svg>

<style>
  .ic { display: block; flex: 0 0 auto; }
</style>
