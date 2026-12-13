<script lang="ts">
  /// 用量柱图：手绘 SVG，柱高按桶请求数归一化；缺口桶（metrics=null）不画柱。
  import type { UsageBucket } from "./types";

  let { buckets }: { buckets: UsageBucket[] } = $props();

  const W = 100;
  const H = 46;

  const bars = $derived.by(() => {
    const values = buckets.map((b) => (b.metrics ? b.metrics.request_count : null));
    let max = 0;
    for (const v of values) if (v != null) max = Math.max(max, v);
    const slot = values.length > 0 ? W / values.length : W;
    const width = Math.max(1.2, slot * 0.62);
    return values.map((v, index) => {
      if (v == null || max <= 0) return null;
      const h = Math.max(2, (v / max) * (H - 4));
      return {
        x: index * slot + (slot - width) / 2,
        y: H - h,
        width,
        height: h,
        last: index === values.length - 1,
      };
    });
  });
</script>

<svg class="chart" viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none" data-testid="usage-chart" aria-label="用量趋势">
  {#each bars as bar, index (index)}
    {#if bar}
      <rect
        x={bar.x}
        y={bar.y}
        width={bar.width}
        height={bar.height}
        rx="0.8"
        class:last={bar.last}
      />
    {/if}
  {/each}
</svg>

<style>
  .chart {
    display: block;
    width: 100%;
    height: 46px;
  }

  rect {
    fill: color-mix(in srgb, var(--ink) 26%, transparent);
  }

  rect.last {
    fill: var(--blue);
  }
</style>
