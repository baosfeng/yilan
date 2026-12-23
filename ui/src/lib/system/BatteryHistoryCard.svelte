<script lang="ts">
  import { systemHistory, type HistoryRange } from "./api";
  import { historySegments } from "./history";

  /// 系统总览「电池历史」卡：电量 % 近 1 小时（原型 panel/07-system.html .ph-sys-hist 的线性小图）。
  /// 指标历史没有 2h 档，取最近的 1h 档；整桶缺失处断线，不补 0。
  const RANGE: HistoryRange = "1h";
  type Row = { ts_ms: number } & Record<string, number | null>;
  const fillId = $props.id();
  const W = 380;
  const H = 38;
  const PAD = 2;
  const TOP = 6;
  const BASELINE = H - PAD;

  let points = $state<Row[]>([]);
  let loading = $state(true);
  let failed = $state(false);

  $effect(() => {
    let alive = true;
    systemHistory(RANGE)
      .then((history) => {
        if (!alive) return;
        points = history.points as unknown as Row[];
        loading = false;
        failed = false;
      })
      .catch(() => {
        if (!alive) return;
        points = [];
        loading = false;
        failed = true;
      });
    return () => {
      alive = false;
    };
  });

  const hasData = $derived(
    points.some((point) => typeof point.battery_percent === "number" && Number.isFinite(point.battery_percent)),
  );

  function areaOf(segment: string): string {
    const coords = segment.match(/[ML][\d.]+,[\d.]+/g);
    if (!coords || coords.length < 2) return "";
    const startX = coords[0].slice(1).split(",")[0];
    const endX = coords[coords.length - 1].slice(1).split(",")[0];
    return `${segment} L${endX},${BASELINE} L${startX},${BASELINE} Z`;
  }

  const chart = $derived.by(() => {
    const segments = historySegments(points, "battery_percent", 100, W, H, PAD, TOP);
    return { line: segments.join(" "), areas: segments.map(areaOf) };
  });

  function timeLabel(ms: number | undefined): string {
    if (ms === undefined) return "—";
    const date = new Date(ms);
    return `${String(date.getHours()).padStart(2, "0")}:${String(date.getMinutes()).padStart(2, "0")}`;
  }
</script>

<section class="ph-card ph-sys-hist" aria-label="电池历史" data-od-id="sy-hist">
  <div class="ph-sys-chead">
    <span class="ph-sys-ctitle green">电池历史</span>
    <span class="ph-muted">电量 % · 近 1 小时</span>
  </div>
  {#if hasData}
    <svg viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none" aria-hidden="true">
      <defs>
        <linearGradient id={fillId} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stop-color="var(--success-fill)" stop-opacity="0.22" />
          <stop offset="1" stop-color="var(--success-fill)" stop-opacity="0" />
        </linearGradient>
      </defs>
      <line class="grid" x1="0" x2={W} y1="12" y2="12" />
      <line class="grid" x1="0" x2={W} y1="24" y2="24" />
      {#each chart.areas as d, i (i)}
        {#if d}<path {d} fill={`url(#${fillId})`} />{/if}
      {/each}
      {#if chart.line}
        <path
          d={chart.line}
          fill="none"
          stroke="var(--success-fill)"
          stroke-width="1.6"
          stroke-linecap="round"
          stroke-linejoin="round"
          vector-effect="non-scaling-stroke"
        />
      {/if}
    </svg>
    <div class="axis">
      <span>{timeLabel(points[0]?.ts_ms)}</span>
      <span>1 小时前</span>
      <span>{timeLabel(points[points.length - 1]?.ts_ms)}</span>
    </div>
  {:else}
    <p class="ph-sys-msg">{failed ? "历史读取失败 —" : loading ? "载入历史…" : "暂无历史采样 —"}</p>
  {/if}
</section>
