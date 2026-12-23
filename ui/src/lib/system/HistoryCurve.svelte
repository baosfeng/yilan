<script lang="ts">
  import { formatBytesShort, formatPercent, formatPower, formatRate, formatTemp } from "../format";
  import { pickDirectory } from "../settings/api";
  import { historySegments, historyValue, latestValue, sensorHistoryRows } from "./history";
  import {
    HISTORY_RANGES,
    SENSOR_HISTORY_RANGES,
    systemHistory,
    systemHistoryExport,
    systemSensorHistory,
    type HistoryExportFormat,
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
    /// 实时值文案（如传感器当前读数）：给定时覆盖图例里的「最近历史值」。
    liveText = undefined,
    /// 原型锚点：卡片本体 / 范围分段 / 绘图区（仅原型锚点存在时传入）。
    anchor = undefined,
    rangeAnchor = undefined,
    plotAnchor = undefined,
    hidden = false,
  }: {
    title: string;
    series: HistorySeriesSpec[];
    /// percent = 0..=1 占比；percent100 = 0..=100；celsius = 温度；其余按各自单位格式化并取序列最大值作 yMax。
    unit?: "percent" | "percent100" | "rate" | "bytes" | "watts" | "rpm" | "celsius";
    accent?: "blue" | "cyan" | "green" | "violet" | "amber" | "red";
    initialRange?: HistoryRange;
    exportable?: boolean;
    mode?: "metrics" | "sensors";
    liveText?: Record<string, string>;
    anchor?: string;
    rangeAnchor?: string;
    plotAnchor?: string;
    hidden?: boolean;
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

  /// 历史卡内联导出（原型 memory 详情）：目录选择器 → system_history_export。
  let exporting = $state(false);
  let exportMessage = $state("");
  let exportFailed = $state(false);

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

  async function exportFile(format: HistoryExportFormat) {
    if (exporting) return;
    const target = range;
    exporting = true;
    exportMessage = "";
    exportFailed = false;
    try {
      const dir = await pickDirectory();
      if (!dir) return;
      const path = await systemHistoryExport(target, format, dir);
      exportMessage = `已导出：${path}`;
    } catch (err) {
      exportFailed = true;
      exportMessage = `导出失败：${err instanceof Error ? err.message : String(err)}`;
    } finally {
      exporting = false;
    }
  }
</script>

<section class="sys-card sys-chart-card" aria-label={title} data-od-id={anchor} hidden={hidden}>
  <div class="sys-chead">
    <span class="sys-ctitle"><i class="sys-dot {accent}"></i>{title}</span>
    <div class="sys-seg" role="group" aria-label={title + " 时间范围"} data-od-id={rangeAnchor}>
      {#each ranges as option (option)}
        <button
          type="button"
          aria-pressed={option === range}
          onclick={() => (range = option)}
        >{option}</button>
      {/each}
    </div>
  </div>
  <div class="sys-chart-sub">
    <div class="sys-legend">
      {#each series as item (item.key)}
        <span class="sys-leg">
          <i style={"background:" + item.color}></i>{item.label}
          <b>{liveText?.[item.key] ?? latest(item.key)}</b>
        </span>
      {/each}
    </div>
    {#if exportable}
      <span class="sys-exp-actions">
        <button type="button" class="sys-btn" disabled={exporting} onclick={() => exportFile("csv")}>导出 CSV</button>
        <button type="button" class="sys-btn" disabled={exporting} onclick={() => exportFile("json")}>导出 JSON</button>
      </span>
    {/if}
  </div>
  <div class="sys-plot" data-od-id={plotAnchor}>
    {#if !hasData}
      <p class="sys-empty">{failed ? "历史读取失败 —" : loading ? "载入历史…" : "暂无历史采样 —"}</p>
    {:else}
      <span class="sys-ymax">{formatValue(chart.yMax)}</span>
      <svg
        class="sys-chart"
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
              class="line"
              d={path.d}
              stroke={path.color}
            />
          {/if}
        {/each}
      </svg>
      <div class="sys-axis">
        <span>{timeLabel(points[0]?.ts_ms)}</span>
        <span class="hint">{loading ? "载入中…" : "近 " + range}</span>
        <span>{timeLabel(points[points.length - 1]?.ts_ms)}</span>
      </div>
    {/if}
  </div>
  {#if exportable && exportMessage}
    <p class="sys-exp-msg" class:ok={!exportFailed} class:err={exportFailed} role="status">{exportMessage}</p>
  {/if}
</section>
