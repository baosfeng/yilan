<script lang="ts">
  /// 用量柱图：手绘 SVG，柱高按桶请求数归一化；无请求的桶不画柱，全部无数据显示空态一行。
  import type { UsageBucket } from "./types";
  import { USAGE_CHART_HEIGHT, USAGE_CHART_WIDTH, usageBars } from "./usage";

  let { buckets }: { buckets: UsageBucket[] } = $props();

  const chart = $derived(usageBars(buckets));
</script>

{#if chart.hasData}
  <svg class="chart" viewBox={`0 0 ${USAGE_CHART_WIDTH} ${USAGE_CHART_HEIGHT}`} preserveAspectRatio="none" data-testid="usage-chart" aria-label="用量趋势">
    {#each chart.bars as bar, index (index)}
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
{:else}
  <div class="empty" data-testid="usage-chart-empty">暂无分时数据</div>
{/if}

<style>
  .chart {
    display: block;
    width: 100%;
    height: 46px;
  }

  .empty {
    display: flex;
    align-items: center;
    justify-content: center;
    height: 46px;
    font-size: 11px;
    color: var(--ink-3);
  }

  rect {
    fill: color-mix(in srgb, var(--ink) 26%, transparent);
  }

  rect.last {
    fill: var(--blue);
  }
</style>
