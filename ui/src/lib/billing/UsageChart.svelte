<script lang="ts">
  /// 用量趋势折线图：真实桶点 + 单调三次插值细分采样，渐变面积填充；悬浮/拖动显示最近真实桶的读数。
  /// 0 是有效基线点，null 断线；采样再密也只是插值曲线，读数只报真实桶值。
  import type { UsagePoint } from "./usage";
  import { USAGE_BASELINE_Y, USAGE_CHART_HEIGHT, USAGE_CHART_WIDTH, usageBucketLabel, usageCurve } from "./usage";
  import { formatCount } from "./format";
  import type { UsageView } from "./types";

  let { usage }: { usage: UsageView } = $props();

  const uid = $props.id();
  let plotWidth = $state(0);
  let activeIndex = $state<number | null>(null);

  const width = $derived(plotWidth > 0 ? plotWidth : USAGE_CHART_WIDTH);
  const curve = $derived(usageCurve(usage.buckets, width, USAGE_CHART_HEIGHT));
  const active = $derived(activeIndex == null ? null : (curve.points.find((point) => point.index === activeIndex) ?? null));
  const activeLabel = $derived(active ? usageBucketLabel(active, usage.granularity) : "");
  const gradient = $derived(`usage-area-${uid}`);

  /// 取最近的已知真实桶；离得太远则清掉高亮。
  function inspect(event: PointerEvent): void {
    if (!curve.hasData) return;
    const rect = (event.currentTarget as Element).getBoundingClientRect();
    if (rect.width <= 0) return;
    const x = ((event.clientX - rect.left) / rect.width) * width;
    let nearest: UsagePoint | null = null;
    let distance = Infinity;
    for (const point of curve.points) {
      const delta = Math.abs(point.x - x);
      if (delta < distance) {
        distance = delta;
        nearest = point;
      }
    }
    activeIndex = nearest && distance <= 24 ? nearest.index : null;
  }
</script>

{#if curve.hasData}
  <div class="plot" bind:clientWidth={plotWidth} data-testid="usage-chart">
    <div class="readout" data-testid="usage-readout">
      <span>峰值 <b>{formatCount(curve.max)}</b> 次</span>
      <span class="sp"></span>
      {#if active}
        <span class="picked" data-testid="usage-picked">{activeLabel} · <b>{formatCount(active.value)}</b> 次</span>
      {:else if curve.last}
        <span>最新 <b>{formatCount(curve.last.value)}</b> 次</span>
      {/if}
    </div>
    <svg
      class="trend"
      width={width}
      height={USAGE_CHART_HEIGHT}
      viewBox={`0 0 ${width} ${USAGE_CHART_HEIGHT}`}
      role="img"
      aria-label={`近 ${usage.range} 请求趋势：峰值 ${formatCount(curve.max)} 次`}
      onpointermove={inspect}
      onpointerdown={inspect}
      onpointerleave={() => (activeIndex = null)}
      onpointercancel={() => (activeIndex = null)}
    >
      <defs>
        <linearGradient id={gradient} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" class="fill-top" />
          <stop offset="70%" class="fill-mid" />
          <stop offset="100%" class="fill-bottom" />
        </linearGradient>
      </defs>
      <line class="baseline" x1="0" x2={width} y1={USAGE_BASELINE_Y} y2={USAGE_BASELINE_Y} />
      {#each curve.areas as d, index (index)}
        <path d={d} fill={`url(#${gradient})`} />
      {/each}
      {#each curve.lines as d, index (index)}
        <path class="line" d={d} />
      {/each}
      {#each curve.dots as dot (dot.index)}
        <circle class="point" cx={dot.x} cy={dot.y} r="1.6" />
      {/each}
      {#if curve.last}
        <circle class="last-halo" cx={curve.last.x} cy={curve.last.y} r="4.6" />
        <circle class="last-dot" cx={curve.last.x} cy={curve.last.y} r="2.3" />
      {/if}
      {#if active}
        <line class="crosshair" x1={active.x} x2={active.x} y1="2" y2={USAGE_BASELINE_Y} />
        <circle class="active-dot" cx={active.x} cy={active.y} r="3" />
      {/if}
    </svg>
  </div>
{:else}
  <div class="empty" data-testid="usage-chart-empty">暂无分时数据</div>
{/if}

<style>
  .plot {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 1px;
    width: 100%;
    min-width: 0;
    cursor: crosshair;
    touch-action: pan-y;
    user-select: none;
  }

  .readout {
    display: flex;
    align-items: baseline;
    gap: 4px;
    height: 15px;
    font-size: 11px;
    line-height: 15px;
    color: var(--ink-2);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    overflow: hidden;
  }

  .readout > span:first-child { flex: none; }

  .readout b {
    font-family: var(--font-num);
    font-weight: 600;
    color: var(--ink);
  }

  .readout .sp { flex: 1; min-width: 4px; }

  /* 跨天 + 七位数的长读数在窄宽度下省略，不撑破卡片。 */
  .picked {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .picked b { color: var(--accent-ink); }

  .trend {
    display: block;
    width: 100%;
    height: 64px;
    overflow: visible;
    cursor: crosshair;
    touch-action: pan-y;
    user-select: none;
  }

  .empty {
    display: flex;
    align-items: center;
    justify-content: center;
    height: 64px;
    font-size: 11px;
    color: var(--ink-3);
  }

  .baseline {
    stroke: var(--hairline);
    stroke-width: 1;
  }

  .line {
    fill: none;
    stroke: var(--accent);
    stroke-width: 1.6;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .fill-top { stop-color: var(--accent); stop-opacity: 0.3; }
  .fill-mid { stop-color: var(--accent); stop-opacity: 0.08; }
  .fill-bottom { stop-color: var(--accent); stop-opacity: 0; }

  .point { fill: var(--accent); }
  .last-halo { fill: color-mix(in srgb, var(--accent) 22%, transparent); }
  .last-dot,
  .active-dot {
    fill: var(--accent);
    stroke: var(--raised);
    stroke-width: 1.4;
  }

  .crosshair {
    stroke: var(--ink-3);
    stroke-width: 1;
    stroke-dasharray: 2 2;
    opacity: 0.55;
    pointer-events: none;
  }
</style>
