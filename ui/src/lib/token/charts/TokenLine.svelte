<script lang="ts">
  /// 命中率走势：null 桶断开（不连线、不落底），孤立点画小圆点。
  import { formatRate } from "../format";

  let {
    values,
    labels = [],
    height = 88,
    tone = "var(--violet)",
  }: { values: (number | null)[]; labels?: string[]; height?: number; tone?: string } = $props();

  const PAD_L = 42;
  const PAD_R = 8;
  const PAD_T = 6;
  const PAD_B = 14;

  let width = $state(0);

  const plotW = $derived(Math.max(24, width - PAD_L - PAD_R));
  const plotH = $derived(Math.max(24, height - PAD_T - PAD_B));

  const valid = $derived(values.filter((value): value is number => value != null));

  const range = $derived.by(() => {
    if (valid.length === 0) return { lo: 0, hi: 1 };
    let lo = Math.min(...valid);
    let hi = Math.max(...valid);
    if (hi - lo < 0.002) {
      const mid = (hi + lo) / 2;
      lo = Math.max(0, mid - 0.004);
      hi = Math.min(1, mid + 0.004);
    }
    const pad = (hi - lo) * 0.15;
    return { lo: Math.max(0, lo - pad), hi: Math.min(1, hi + pad) };
  });

  function xOf(index: number): number {
    if (values.length <= 1) return PAD_L + plotW / 2;
    return PAD_L + (index / (values.length - 1)) * plotW;
  }

  function yOf(value: number): number {
    const span = range.hi - range.lo || 1;
    return PAD_T + plotH - ((value - range.lo) / span) * plotH;
  }

  /// 连续段：null 处断开；单点段单独画圆点。
  const segments = $derived.by(() => {
    const result: { points: { x: number; y: number }[]; isolated: boolean }[] = [];
    let current: { x: number; y: number }[] = [];
    values.forEach((value, index) => {
      if (value == null) {
        if (current.length > 0) {
          result.push({ points: current, isolated: current.length === 1 });
          current = [];
        }
        return;
      }
      current.push({ x: xOf(index), y: yOf(value) });
    });
    if (current.length > 0) result.push({ points: current, isolated: current.length === 1 });
    return result;
  });

  function pathOf(points: { x: number; y: number }[]): string {
    return points
      .map((point, index) => `${index === 0 ? "M" : "L"}${point.x.toFixed(2)},${point.y.toFixed(2)}`)
      .join(" ");
  }

  const gridRatios = [0, 0.5, 1];
</script>

<div class="chart" bind:clientWidth={width} data-testid="token-line">
  {#if width > 0}
    <svg width={width} height={height} viewBox={`0 0 ${width} ${height}`} role="img" aria-label="缓存命中率走势">
      {#each gridRatios as ratio (ratio)}
        <line
          x1={PAD_L}
          x2={width - PAD_R}
          y1={PAD_T + plotH - ratio * plotH}
          y2={PAD_T + plotH - ratio * plotH}
          stroke="var(--line)"
          stroke-width="1"
          stroke-dasharray="2 3"
        />
        <text
          x={PAD_L - 5}
          y={PAD_T + plotH - ratio * plotH + 3}
          text-anchor="end"
          font-size="8.5"
          fill="var(--ink-3)"
        >{formatRate(range.lo + (range.hi - range.lo) * ratio)}</text>
      {/each}
      {#if segments.length === 0}
        <text x={PAD_L + plotW / 2} y={PAD_T + plotH / 2} text-anchor="middle" font-size="9.5" fill="var(--ink-3)">
          无有效桶 · {values.length} 桶
        </text>
      {:else}
        {#each segments as segment, index (index)}
          {#if segment.isolated}
            <circle cx={segment.points[0].x} cy={segment.points[0].y} r="2.4" fill={tone} stroke="var(--card)" stroke-width="1" />
          {:else}
            <path d={pathOf(segment.points)} fill="none" stroke={tone} stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" />
          {/if}
        {/each}
      {/if}
      {#each [0, values.length - 1] as index (index)}
        {#if labels[index]}
          <text
            x={index === 0 ? PAD_L : width - PAD_R}
            y={height - 3}
            text-anchor={index === 0 ? "start" : "end"}
            font-size="8"
            fill="var(--ink-3)"
          >{labels[index]}</text>
        {/if}
      {/each}
    </svg>
  {/if}
</div>

<style>
  .chart {
    width: 100%;
    height: 100%;
  }
</style>
