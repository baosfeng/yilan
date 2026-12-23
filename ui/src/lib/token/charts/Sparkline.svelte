<script lang="ts">
  import { sparkPath } from "../viewModel";

  /// 四族卡的小走势（原型 ph-tk-spark，viewBox 0 0 70 26）。空数组不画线。
  let { values = [], color = "var(--accent)", kind = "" }: { values?: number[]; color?: string; kind?: string } = $props();

  const path = $derived(sparkPath(values));
</script>

<svg class="ph-tk-spark" viewBox="0 0 70 26" preserveAspectRatio="none" aria-hidden="true" data-spark={kind}>
  {#if path}
    <path d={path} fill="none" stroke={color} stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" vector-effect="non-scaling-stroke" />
  {/if}
</svg>
