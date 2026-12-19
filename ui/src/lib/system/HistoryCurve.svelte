<script lang="ts">
  import Card from "../Card.svelte";
  import { formatBytesShort, formatPercent, formatPower, formatRate, formatTemp } from "../format";
  import HistoryExport from "./HistoryExport.svelte";
  import { historySegments, historyValue, latestValue, sensorHistoryRows } from "./history";
  import {
    HISTORY_RANGES,
    SENSOR_HISTORY_RANGES,
    systemHistory,
    systemSensorHistory,
    type HistoryRange,
    type HistorySeriesSpec,
    type SensorHistoryRange,
  } from "./api";

  /// 历史点统一成「时间戳 + 任意序列 key」：指标历史（扁平列）与传感器历史（per-series）都映射到这里。
  type Row = { ts_ms: number } & Record<string, number | null>;

  let {
    title,
    series,
    unit = "percent",
    accent = "blue",
    initialRange = "24h",
    exportable = false,
    /// metrics = system_history（扁平列）；sensors = system_sensor_history（M16.4 白名单温度 / 风扇）。
    mode = "metrics",
  }: {
    title: string;
    series: HistorySeriesSpec[];
    /// percent = 0..=1 占比；percent100 = 0..=100；celsius = 温度；其余按各自单位格式化并取序列最大值作 yMax。
    unit?: "percent" | "percent100" | "rate" | "bytes" | "watts" | "rpm" | "celsius";
    accent?: "blue" | "cyan" | "green" | "violet" | "amber" | "red";
    initialRange?: HistoryRange;
    exportable?: boolean;
    mode?: "metrics" | "sensors";
  } = $props();

  const W = 300;
  const H = 88;
  const PAD = 2;
  /// 顶部让给 ymax 标签的空白带：峰值曲线落在标签下沿之下，不再被标签白底遮断。
  const TOP = 22;

  // svelte-ignore state_referenced_locally -- 只读一次初始范围，后续由用户点击改变。
  let range = $state<HistoryRange>(initialRange);
  let points = $state<Row[]>([]);
  let loading = $state(true);
  let failed = $state(false);
  let requestSeq = 0;

  const ranges = $derived(mode === "sensors" ? SENSOR_HISTORY_RANGES : HISTORY_RANGES);

  $effect(() => {
    const selected = range;
    const seq = ++requestSeq;
    loading = true;
    failed = false;
    const request =
      mode === "sensors"
        ? systemSensorHistory(selected as SensorHistoryRange).then(sensorHistoryRows)
        : systemHistory(selected).then((history) => history.points as unknown as Row[]);
    request
      .then((rows) => {
        if (seq !== requestSeq) return;
        points = rows;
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
    series.some((item) => points.some((point) => historyValue(point, item.key) !== null)),
  );

  function formatValue(value: number): string {
    switch (unit) {
      case "percent":
        return formatPercent(value);
      case "percent100":
        return formatPercent(value / 100);
      case "rate":
        return formatRate(value);
      case "bytes":
        return formatBytesShort(value);
      case "watts":
        return formatPower(value);
      case "rpm":
        return Math.round(value) + " RPM";
      case "celsius":
        return formatTemp(value);
    }
  }

  function latest(key: string): string {
    const value = latestValue(points, key);
    return value === null ? "—" : formatValue(value);
  }

  function timeLabel(ms: number | undefined): string {
    if (ms === undefined) return "—";
    const date = new Date(ms);
    const hh = String(date.getHours()).padStart(2, "0");
    const mm = String(date.getMinutes()).padStart(2, "0");
    if (range === "24h" || range === "7d") {
      return date.getMonth() + 1 + "/" + date.getDate() + " " + hh + ":" + mm;
    }
    return hh + ":" + mm;
  }

  const chart = $derived.by(() => {
    let yMax = 1;
    if (unit !== "percent") {
      yMax = 0;
      for (const point of points) {
        for (const item of series) {
          const value = historyValue(point, item.key);
          if (value !== null) yMax = Math.max(yMax, value);
        }
      }
      if (yMax <= 0) yMax = 1;
    }
    const paths: { key: string; color: string; d: string }[] = [];
    for (const item of series) {
      const segments = historySegments(points, item.key, yMax, W, H, PAD, TOP);
      paths.push({ key: item.key, color: item.color, d: segments.join(" ") });
    }
    return { yMax, paths };
  });
</script>

<Card {title} {accent}>
  {#snippet right()}
    <div class="head">
      <div class="legend">
        {#each series as item (item.key)}
          <span class="leg">
            <i style={"background:" + item.color}></i>{item.label}
            <b>{latest(item.key)}</b>
          </span>
        {/each}
      </div>
      <div class="ranges" role="group" aria-label={title + " 时间范围"}>
        {#each ranges as option (option)}
          <button
            type="button"
            class:on={option === range}
            aria-pressed={option === range}
            onclick={() => (range = option)}
          >{option}</button>
        {/each}
      </div>
    </div>
  {/snippet}
  {#if exportable}
    <div class="tools"><HistoryExport {range} /></div>
  {/if}
  <div class="plot">
    {#if !hasData}
      <p class="empty">{failed ? "历史读取失败 —" : loading ? "载入历史…" : "暂无历史采样 —"}</p>
    {:else}
      <span class="ymax">{formatValue(chart.yMax)}</span>
      <svg
        class="chart"
        viewBox={"0 0 " + W + " " + H}
        preserveAspectRatio="none"
        role="img"
        aria-label={title}
      >
        {#each [0.25, 0.5, 0.75] as tick (tick)}
          <line class="grid" x1="0" x2={W} y1={H * tick} y2={H * tick} />
        {/each}
        <line class="base" x1="0" x2={W} y1={H - PAD} y2={H - PAD} />
        {#each chart.paths as path (path.key)}
          {#if path.d}
            <path
              d={path.d}
              fill="none"
              stroke={path.color}
              stroke-width="1.6"
              stroke-linejoin="round"
              stroke-linecap="round"
              vector-effect="non-scaling-stroke"
            />
          {/if}
        {/each}
      </svg>
      <div class="axis">
        <span>{timeLabel(points[0]?.ts_ms)}</span>
        <span class="hint">{loading ? "载入中…" : "近 " + range}</span>
        <span>{timeLabel(points[points.length - 1]?.ts_ms)}</span>
      </div>
    {/if}
  </div>
</Card>

<style>
  .head {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    flex-wrap: wrap;
    gap: 4px 10px;
    min-width: 0;
  }

  .legend {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 2px 10px;
    font-size: 11.5px;
    line-height: 1.3;
    color: var(--ink-2);
    min-width: 0;
  }

  .leg {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    white-space: nowrap;
  }

  .leg i {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    display: inline-block;
    flex: 0 0 auto;
  }

  .leg b {
    color: var(--ink);
    font-weight: 650;
    font-variant-numeric: tabular-nums;
  }

  /* 时间档：macOS segmented——槽底 --fill、选中片 --control + 高光，整条 28px 可点。 */
  .ranges {
    display: inline-flex;
    align-items: center;
    gap: 1px;
    height: 28px;
    padding: 1px;
    border-radius: var(--r-control);
    background: var(--fill);
    flex: 0 0 auto;
  }

  .ranges button {
    appearance: none;
    border: 0;
    background: transparent;
    color: var(--ink-2);
    font: inherit;
    font-size: 11.5px;
    line-height: 1;
    height: 26px;
    padding: 0 8px;
    border-radius: 6px;
    font-variant-numeric: tabular-nums;
    cursor: default;
    transition: background var(--dur-fast) var(--ease), color var(--dur-fast) var(--ease);
  }

  .ranges button:hover { color: var(--ink); }

  .ranges button.on {
    background: var(--control);
    color: var(--ink);
    font-weight: 600;
    box-shadow:
      var(--control-highlight),
      0 0.5px 1.5px color-mix(in srgb, var(--ink) 16%, transparent);
  }

  .tools {
    display: flex;
    justify-content: flex-end;
    margin: 0 0 2px;
  }

  .plot { position: relative; }

  .chart {
    width: 100%;
    height: 56px;
    display: block;
    margin-top: 0;
  }

  .grid {
    stroke: var(--track);
    stroke-width: 1;
    vector-effect: non-scaling-stroke;
  }

  .base {
    stroke: var(--hairline-strong);
    stroke-width: 1;
    vector-effect: non-scaling-stroke;
  }

  .ymax {
    position: absolute;
    top: 0;
    left: 1px;
    font-size: 11px;
    line-height: 1;
    color: var(--ink-3);
    background: var(--card);
    padding: 0 2px;
    border-radius: 3px;
    pointer-events: none;
    font-variant-numeric: tabular-nums;
  }

  .axis {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    font-size: 11px;
    line-height: 1.25;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
    margin-top: 2px;
  }

  .hint { color: var(--ink-2); }

  .empty {
    margin: 14px 0 12px;
    text-align: center;
    font-size: 12px;
    color: var(--ink-3);
  }
</style>
