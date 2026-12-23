<script lang="ts">
  /// 统一图标入口：symbol 名来自契约表，未知名字退化为圆点（不抛错）。
  /// class="ic" 让原型的 .bt-*/.ph-b-* 尺寸规则（.rd-billing .bt-back .ic 等）生效。
  import { ICONS } from "./icons";

  let { name, size = 13, class: cls = "" }: { name: string; size?: number; class?: string } = $props();
  const body = $derived(ICONS[name] ?? ICONS.dot);
</script>

<svg
  class={`ic ${cls}`.trim()}
  width={size}
  height={size}
  viewBox="0 0 16 16"
  fill="none"
  stroke="currentColor"
  stroke-width="1.5"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
>{@html body}</svg>

<style>
  svg {
    display: block;
    flex: 0 0 auto;
    overflow: visible;
  }
</style>
