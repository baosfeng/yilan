<script lang="ts">
  import { HISTORY_RANGES, systemHistory, type HistoryRange } from "../system/api";
  import { historySegments, historyValue } from "../system/history";

  /// 历史点统一成「时间戳 + 序列 key」，与 system/history 的 helper 口径一致。
  type Row = { ts_ms: number } & Record<string, number | null>;

  const W = 300;
  const H = 54;
  const PAD = 2;
  /// 顶部 / 底部留白：网络页 hero 不画 ymax 标签，峰值可以顶到上沿。
  const TOP = 2;
  const BASELINE = H - PAD;
  const RANGE_LABEL: Record<HistoryRange, string> = {
    "1h": "1 小时",
    "6h": "6 小时",
    "24h": "24 小时",
    "7d": "7 天",
  };

  /// 内嵌在 hero 里的专属历史壳：系统页共用 HistoryCurve 不动，这里复用同一套 helper 与数据源。
  const fillId = $props.id();

  let range = $state<HistoryRange>("24h");
  let points = $state<Row[]>([]);
  let loading = $state(true);
  let failed = $state(false);
  let requestSeq = 0;

  $effect(() => {
    const selected = range;
    const seq = ++requestSeq;
    loading = true;
    failed = false;
    systemHistory(selected)
      .then((history) => {
        if (seq !== requestSeq) return;
        points = history.points as unknown as Row[];
        loading = false;
      })
      .catch(() => {
        if (seq !== requestSeq) return;
        points = [];
        loading = false;
        failed = true;
      });
  });

  const hasData = $derived(
    points.some((point) => historyValue(point, "rx_bps") !== null || historyValue(point, "tx_bps") !== null),
  );

  function fmt(value: number): string {
    return value.toFixed(2);
  }

  /// 把「M x,y L x,y …」段闭合成面积：起点与终点落到基线上。单点段没有面积，返回空串。
  function areaOf(segment: string): string {
    const coords = segment.match(/[ML][\d.]+,[\d.]+/g);
    if (!coords || coords.length < 2) return "";
    const startX = coords[0].slice(1).split(",")[0];
    const endX = coords[coords.length - 1].slice(1).split(",")[0];
    return `${segment} L${endX},${BASELINE} L${startX},${BASELINE} Z`;
  }

  /// 末个有效点（跳过尾部 null），画与原型一致的端点圆点。
  function endPoint(key: string, yMax: number): { x: number; y: number } | null {
    for (let i = points.length - 1; i >= 0; i--) {
      const value = historyValue(points[i], key);
      if (value === null) continue;
      const ratio = Math.min(1, Math.max(0, value / yMax));
      return {
        x: points.length <= 1 ? 0 : (i / (points.length - 1)) * W,
        y: H - PAD - ratio * (H - PAD - TOP),
      };
    }
    return null;
  }

  const chart = $derived.by(() => {
    let yMax = 0;
    for (const point of points) {
      for (const key of ["rx_bps", "tx_bps"]) {
        const value = historyValue(point, key);
        if (value !== null) yMax = Math.max(yMax, value);
      }
    }
    if (yMax <= 0) yMax = 1;
    const rx = historySegments(points, "rx_bps", yMax, W, H, PAD, TOP);
    const tx = historySegments(points, "tx_bps", yMax, W, H, PAD, TOP);
    return {
      rx,
      rxArea: rx.map(areaOf),
      tx,
      rxEnd: endPoint("rx_bps", yMax),
      txEnd: endPoint("tx_bps", yMax),
    };
  });

  function timeLabel(ms: number | undefined): string {
    if (ms === undefined) return "—";
    const date = new Date(ms);
    const hh = String(date.getHours()).padStart(2, "0");
    const mm = String(date.getMinutes()).padStart(2, "0");
    if (range === "24h" || range === "7d") {
      const md = `${String(date.getMonth() + 1).padStart(2, "0")}-${String(date.getDate()).padStart(2, "0")}`;
      return `${md} ${hh}:${mm}`;
    }
    return `${hh}:${mm}`;
  }
</script>

<div class="n2-hist-head">
  <span class="n2-block-title">速率历史</span>
  <span class="n2-legend"><i class="n2-ld down"></i>下行<i class="n2-ld up"></i>上行</span>
  <div class="n2-range" role="group" aria-label="速率历史时间范围">
    {#each HISTORY_RANGES as option (option)}
      <button
        type="button"
        class:on={option === range}
        aria-pressed={option === range}
        onclick={() => (range = option)}
      >{option}</button>
    {/each}
  </div>
</div>
<div class="n2-plot">
  {#if !hasData}
    <p class="n2-chart-empty">{failed ? "历史读取失败 —" : loading ? "载入历史…" : "暂无历史采样 —"}</p>
  {:else}
    <svg
      class="nchart"
      viewBox={`0 0 ${W} ${H}`}
      preserveAspectRatio="none"
      role="img"
      aria-label="速率历史曲线"
    >
      <defs>
        <linearGradient id={fillId} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stop-color="var(--series-down)" stop-opacity="0.22" />
          <stop offset="1" stop-color="var(--series-down)" stop-opacity="0" />
        </linearGradient>
      </defs>
      {#each [0.33, 0.67] as tick (tick)}
        <line class="ngrid" x1="0" x2={W} y1={H * tick} y2={H * tick} />
      {/each}
      {#each chart.rxArea as d, i (i)}
        {#if d}<path {d} fill={`url(#${fillId})`} />{/if}
      {/each}
      {#each chart.tx as d, i (i)}
        {#if d}
          <path
            {d}
            fill="none"
            stroke="var(--series-up)"
            stroke-width="1.5"
            stroke-linecap="round"
            vector-effect="non-scaling-stroke"
          />
        {/if}
      {/each}
      {#each chart.rx as d, i (i)}
        {#if d}
          <path
            {d}
            fill="none"
            stroke="var(--series-down)"
            stroke-width="1.8"
            stroke-linecap="round"
            vector-effect="non-scaling-stroke"
          />
        {/if}
      {/each}
      {#if chart.rxEnd}
        <circle
          cx={fmt(chart.rxEnd.x)}
          cy={fmt(chart.rxEnd.y)}
          r="2.6"
          fill="var(--series-down)"
          stroke="var(--card)"
          stroke-width="1"
        />
      {/if}
      {#if chart.txEnd}
        <circle
          cx={fmt(chart.txEnd.x)}
          cy={fmt(chart.txEnd.y)}
          r="2.2"
          fill="var(--series-up)"
          stroke="var(--card)"
          stroke-width="1"
        />
      {/if}
    </svg>
    <div class="n2-axis">
      <span>{timeLabel(points[0]?.ts_ms)}</span>
      <span>{loading ? "载入中…" : `近 ${RANGE_LABEL[range]}`}</span>
      <span class="now">现在</span>
    </div>
  {/if}
</div>
