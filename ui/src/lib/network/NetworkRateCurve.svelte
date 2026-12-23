<script lang="ts">
  import { formatRate } from "../format";
  import type { NetworkSeriesPoint } from "../system/api";

  /// 进程流量详情曲线（原型 panel/02-network-process.html .ph-n-curve）。
  let {
    points,
    loading = false,
    failed = false,
    minutes = 5,
    label = "",
  }: {
    points: NetworkSeriesPoint[];
    loading?: boolean;
    failed?: boolean;
    minutes?: number;
    label?: string;
  } = $props();

  const W = 300;
  const H = 88;
  const PAD = 2;
  /// 与 HistoryCurve 同一顶部留白：峰值曲线落在 .ymax 标签下沿之外。
  const TOP = 22;

  const chart = $derived.by(() => {
    let yMax = 0;
    for (const point of points) yMax = Math.max(yMax, point.rx_bps, point.tx_bps);
    if (yMax <= 0) yMax = 1;
    const path = (values: number[]) => {
      if (points.length < 2) return "";
      return values
        .map((value, index) => {
          const x = (index / (values.length - 1)) * W;
          const ratio = Math.min(1, Math.max(0, value / yMax));
          const y = H - PAD - ratio * (H - PAD - TOP);
          return `${index === 0 ? "M" : "L"}${x.toFixed(2)},${y.toFixed(2)}`;
        })
        .join(" ");
    };
    return {
      yMax,
      rx: path(points.map((point) => point.rx_bps)),
      tx: path(points.map((point) => point.tx_bps)),
    };
  });

  function timeLabel(ms: number | undefined): string {
    if (ms === undefined) return "—";
    const date = new Date(ms);
    const hh = String(date.getHours()).padStart(2, "0");
    const mm = String(date.getMinutes()).padStart(2, "0");
    return `${hh}:${mm}`;
  }
</script>

{#if loading}
  <div class="ph-n-curve" data-od-id="np-curve"><p class="ph-n-empty">载入 {minutes} 分钟历史…</p></div>
{:else if failed}
  <div class="ph-n-curve" data-od-id="np-curve"><p class="ph-n-empty">{minutes} 分钟历史读取失败 —</p></div>
{:else if points.length < 2}
  <div class="ph-n-curve" data-od-id="np-curve"><p class="ph-n-empty">暂无 {minutes} 分钟历史采样 —</p></div>
{:else}
  <div class="ph-n-curve" data-od-id="np-curve">
    <span class="ymax">{formatRate(chart.yMax)}</span>
    <svg
      viewBox={`0 0 ${W} ${H}`}
      preserveAspectRatio="none"
      role="img"
      aria-label={label || `近 ${minutes} 分钟下行 / 上行速率`}
    >
      {#each [0.25, 0.5, 0.75] as tick (tick)}
        <line class="grid" x1="0" x2={W} y1={H * tick} y2={H * tick} />
      {/each}
      <line class="base" x1="0" x2={W} y1={H - PAD} y2={H - PAD} />
      {#if chart.tx}
        <path
          d={chart.tx}
          fill="none"
          stroke="var(--series-up)"
          stroke-width="1.6"
          stroke-linejoin="round"
          stroke-linecap="round"
          vector-effect="non-scaling-stroke"
        />
      {/if}
      {#if chart.rx}
        <path
          d={chart.rx}
          fill="none"
          stroke="var(--series-down)"
          stroke-width="1.6"
          stroke-linejoin="round"
          stroke-linecap="round"
          vector-effect="non-scaling-stroke"
        />
      {/if}
    </svg>
    <div class="axis">
      <span>{timeLabel(points[0]?.ts_ms)}</span>
      <span class="hint"><i class="dot down"></i>下行 <i class="dot up"></i>上行</span>
      <span>{timeLabel(points[points.length - 1]?.ts_ms)}</span>
    </div>
  </div>
{/if}
