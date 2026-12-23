<script lang="ts">
  import { formatBytesShort, formatPercent } from "../format";
  import type { MetricsSnapshot } from "../types";
  import DetailShell from "./DetailShell.svelte";
  import HistoryCurve from "./HistoryCurve.svelte";
  import { memorySegments, pressureBadge } from "./shared";

  let { snap, onBack }: { snap: MetricsSnapshot | null; onBack: () => void } = $props();

  const memory = $derived(snap?.memory ?? null);
  const historySeries = [{ key: "mem_ratio" as const, label: "内存占比", color: "var(--success-fill)" }];
  const pressureSeries = [{ key: "pressure_pct" as const, label: "内存压力", color: "var(--warning-fill)" }];
  const swapSeries = [
    { key: "swap_used" as const, label: "已用", color: "var(--success-fill)" },
    { key: "swap_total" as const, label: "总量", color: "var(--purple-fill)" },
  ];
  const segments = $derived(memorySegments(memory, snap?.mem_total));
  const pressure = $derived(pressureBadge(memory?.pressure));
  const breakdownTotal = $derived(
    memory ? memory.app + memory.wired + memory.compressed + memory.cached : 0,
  );
  const swapUsed = $derived(memory?.swap_used_bytes ?? null);
  const swapTotal = $derived(memory?.swap_total_bytes ?? null);
  const swapText = $derived(
    swapUsed !== null && swapTotal !== null && swapTotal > 0
      ? `${formatBytesShort(swapUsed)} / ${formatBytesShort(swapTotal)}`
      : "—",
  );
  const pressurePercent = $derived(
    typeof memory?.pressure_percent === "number" && Number.isFinite(memory.pressure_percent)
      ? memory.pressure_percent
      : null,
  );
  const segLabel = $derived(
    segments
      ? `内存四段构成：${segments.map((segment) => `${segment.label} ${formatPercent(segment.share)}`).join("、")}，其余为可用内存`
      : "内存四段构成：未采集",
  );
</script>

<DetailShell title="内存详情" subtitle={snap && snap.mem_total > 0 ? `物理内存 ${formatBytesShort(snap.mem_total)}` : "—"} {onBack} dataView="system/memory" anchorPrefix="mem">
  <section class="sys-card" aria-label="内存四段构成" data-od-id="mem-card-usage">
    <div class="sys-chead">
      <span class="sys-ctitle"><i class="sys-dot green"></i>四段构成</span>
      <span class="sys-badge {pressure.tone}">{pressure.text}{pressurePercent !== null ? ` ${Math.round(pressurePercent)}%` : ""}</span>
    </div>
    <div class="sys-segs" role="img" aria-label={segLabel} data-od-id="mem-segs">
      {#if segments}
        {#each segments as segment (segment.key)}
          <span class="sys-seg-part" style={`width:${(segment.share * 100).toFixed(2)}%;background:${segment.color}`}></span>
        {/each}
      {/if}
    </div>
    <div class="sys-mem-grid" data-od-id="mem-grid">
      {#each segments ?? [] as segment, i (segment.key)}
        <div class="sys-mem-item" data-od-id={i === 0 ? "mem-item-0" : i === 3 ? "mem-item-3" : undefined}>
          <i class="sys-dot" style={`background:${segment.color}`}></i>
          <span class="sys-mem-k">{segment.label}</span>
          <span class="sys-mem-v">{formatBytesShort(segment.bytes)}</span>
          <span class="sys-mem-s">{formatPercent(segment.share)}</span>
        </div>
      {:else}
        <p class="sys-empty">四段未采集 —</p>
      {/each}
    </div>
    <div class="sys-mem-total" data-od-id="mem-total">
      <span class="sys-muted">四段合计 {breakdownTotal > 0 ? formatBytesShort(breakdownTotal) : "—"}</span>
      <span class="sys-muted">物理内存 {snap ? formatBytesShort(snap.mem_total) : "—"}</span>
    </div>
    <div class="sys-swap-line" data-od-id="mem-swap"><span class="sys-mem-k">交换空间（已用 / 总量）</span><span class="sys-swap-val">{swapText}</span></div>
  </section>

  <HistoryCurve title="内存历史" accent="green" series={historySeries} exportable anchor="mem-chart-card" rangeAnchor="mem-chart-range" plotAnchor="mem-chart-plot" />
  <HistoryCurve title="内存压力历史" accent="amber" unit="percent100" series={pressureSeries} anchor="mem-pressure-card" />
  <HistoryCurve title="交换空间历史" accent="cyan" unit="bytes" series={swapSeries} anchor="mem-swap-card" />
</DetailShell>
