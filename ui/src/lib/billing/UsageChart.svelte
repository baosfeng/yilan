<script lang="ts">
  /// 面板 / Ollama 详情内嵌用量图（原型 ph-b-chart）：真实桶点 + 单调三次插值 + 渐变面积；
  /// 悬浮 / 拖动显示最近真实桶读数；0 是有效基线点，null 断线。
  import type { UsagePoint } from "./usage";
  import { USAGE_BASELINE_Y, USAGE_CHART_HEIGHT, usageBucketLabel, usageCurve } from "./usage";
  import { formatCount } from "./format";
  import type { UsageView } from "./types";

  let {
    usage,
    chartAnchorId = undefined,
    readoutAnchorId = undefined,
  }: { usage: UsageView; chartAnchorId?: string; readoutAnchorId?: string } = $props();

  const WIDTH = 380;
  const uid = $props.id();
  let activeIndex = $state<number | null>(null);

  const curve = $derived(usageCurve(usage.buckets, WIDTH, USAGE_CHART_HEIGHT));
  const active = $derived(activeIndex == null ? null : (curve.points.find((point) => point.index === activeIndex) ?? null));
  const activeLabel = $derived(active ? usageBucketLabel(active, usage.granularity) : "");
  const gradient = $derived(`ph-usage-area-${uid}`);

  /// 取最近的已知真实桶；离得太远（>24 绘图单位）或落在 null 缺口上则清掉高亮。
  function inspect(event: PointerEvent): void {
    if (!curve.hasData) return;
    const rect = (event.currentTarget as Element).getBoundingClientRect();
    if (rect.width <= 0) return;
    const x = ((event.clientX - rect.left) / rect.width) * WIDTH;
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

<div class="ph-b-chart" data-usage-chart data-od-id={chartAnchorId}>
  <div class="ph-b-readout" data-od-id={readoutAnchorId}>
    <span>峰值 <b>{curve.hasData ? formatCount(curve.max) : "—"}</b> 次</span>
    <span class="sp"></span>
    {#if active}
      <span class="picked" data-testid="usage-picked">{activeLabel} · <b>{formatCount(active.value)}</b> 次</span>
    {:else if curve.last}
      <span class="picked">最新 <b>{formatCount(curve.last.value)}</b> 次</span>
    {/if}
  </div>
  <svg
    viewBox={`0 0 ${WIDTH} ${USAGE_CHART_HEIGHT}`}
    preserveAspectRatio="none"
    role="img"
    aria-label={curve.hasData ? `用量趋势：峰值 ${formatCount(curve.max)} 次` : "用量趋势：暂无有效桶点"}
    onpointermove={inspect}
    onpointerdown={inspect}
    onpointerleave={() => (activeIndex = null)}
    onpointercancel={() => (activeIndex = null)}
  >
    <defs>
      <linearGradient id={gradient} x1="0" y1="0" x2="0" y2="1">
        <stop offset="0" style="stop-color:var(--accent);stop-opacity:0.3" />
        <stop offset="0.7" style="stop-color:var(--accent);stop-opacity:0.08" />
        <stop offset="1" style="stop-color:var(--accent);stop-opacity:0" />
      </linearGradient>
    </defs>
    <line class="baseline" x1="0" x2={WIDTH} y1={USAGE_BASELINE_Y} y2={USAGE_BASELINE_Y} />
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
