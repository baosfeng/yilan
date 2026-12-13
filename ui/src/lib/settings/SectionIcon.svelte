<script lang="ts">
  /// 侧栏图标：13×13 线性图形（stroke=currentColor），每分类一条固定路径，不按关键字猜。
  import type { SectionId } from "./types";

  let { section, size = 13 }: { section: SectionId; size?: number } = $props();
</script>

<svg
  class="icon"
  width={size}
  height={size}
  viewBox="0 0 14 14"
  fill="none"
  stroke="currentColor"
  stroke-width="1.15"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
>
  {#if section === "general"}
    <line x1="1.5" y1="3.5" x2="12.5" y2="3.5" /><circle cx="5" cy="3.5" r="1.5" />
    <line x1="1.5" y1="7" x2="12.5" y2="7" /><circle cx="9" cy="7" r="1.5" />
    <line x1="1.5" y1="10.5" x2="12.5" y2="10.5" /><circle cx="6" cy="10.5" r="1.5" />
  {:else if section === "appearance"}
    <circle cx="7" cy="7" r="5.1" /><path d="M7 1.9a5.1 5.1 0 0 1 0 10.2z" fill="currentColor" stroke="none" />
  {:else if section === "providers"}
    <path d="M1.8 11.2a5.2 5.2 0 0 1 10.4 0" /><path d="M7 10.8 9.6 5.9" />
  {:else if section === "clipboard"}
    <rect x="2.9" y="2.2" width="8.2" height="9.6" rx="1.6" />
    <path d="M5.4 2.2v-.5h3.2v.5" /><line x1="4.9" y1="5.8" x2="9.1" y2="5.8" /><line x1="4.9" y1="8.4" x2="7.8" y2="8.4" />
  {:else if section === "capture"}
    <path d="M4.4 1.6v8.2h8.2" /><path d="M1.4 4.6h8.2v8.2" />
  {:else if section === "transfer"}
    <path d="M1.8 4.9h8.6l-2-2" /><path d="M12.2 9.1H3.6l2 2" />
  {:else if section === "notifications"}
    <path d="M3.9 9.6V6.2a3.1 3.1 0 0 1 6.2 0v3.4l1 1.1H2.9z" /><path d="M5.9 12.1a1.1 1.1 0 0 0 2.2 0" />
  {:else if section === "token"}
    <rect x="1.9" y="8.1" width="2.5" height="4" rx="0.6" /><rect x="5.75" y="5.2" width="2.5" height="6.9" rx="0.6" /><rect x="9.6" y="2.1" width="2.5" height="10" rx="0.6" />
  {:else if section === "system"}
    <rect x="1.5" y="2.3" width="11" height="7.6" rx="1.5" /><line x1="4.9" y1="12.2" x2="9.1" y2="12.2" /><line x1="7" y1="9.9" x2="7" y2="12.2" />
  {:else if section === "permissions"}
    <rect x="2.9" y="6.1" width="8.2" height="5.8" rx="1.5" /><path d="M5 6.1V4.5a2 2 0 0 1 4 0v1.6" />
  {:else}
    <circle cx="7" cy="7" r="5.2" /><line x1="7" y1="6.3" x2="7" y2="9.7" /><circle cx="7" cy="4.3" r="0.62" fill="currentColor" stroke="none" />
  {/if}
</svg>

<style>
  .icon { display: block; flex: 0 0 auto; }
</style>
