<script lang="ts">
  import Card from "../Card.svelte";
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
</script>

<DetailShell title="内存详情" {onBack}>
  <Card title="四段构成" accent="green">
    {#snippet right()}<span class="badge {pressure.tone}">{pressure.text}</span>{/snippet}
    <div class="segs">
      {#if segments}
        {#each segments as segment (segment.key)}
          <span
            class="seg"
            style={`width:${(segment.share * 100).toFixed(2)}%;background:${segment.color}`}
            title={`${segment.label} ${formatBytesShort(segment.bytes)}`}
          ></span>
        {/each}
      {:else}
        <span class="seg-empty">—</span>
      {/if}
    </div>
    <div class="rows">
      {#each segments ?? [] as segment (segment.key)}
        <div class="row">
          <span class="row-label"><i class="dot" style={`background:${segment.color}`}></i>{segment.label}</span>
          <span class="row-value">{formatBytesShort(segment.bytes)}</span>
          <span class="row-share">{formatPercent(segment.share)}</span>
        </div>
      {:else}
        <p class="empty">四段未采集 —</p>
      {/each}
    </div>
    <div class="total">
      <span class="muted">四段合计 {breakdownTotal > 0 ? formatBytesShort(breakdownTotal) : "—"}</span>
      <span class="muted">物理内存 {snap ? formatBytesShort(snap.mem_total) : "—"}</span>
    </div>
  </Card>

  <Card title="交换空间与压力" accent="amber">
    {#snippet right()}<span class="badge {pressure.tone}">{pressure.text}{pressurePercent !== null ? ` ${Math.round(pressurePercent)}%` : ""}</span>{/snippet}
    <div class="rows">
      <div class="row">
        <span class="row-label">交换空间（已用 / 总量）</span>
        <span class="row-value">{swapText}</span>
        <span class="row-share"></span>
      </div>
      <div class="row">
        <span class="row-label">内存压力</span>
        <span class="row-value">{pressurePercent !== null ? `${Math.round(pressurePercent)}%` : pressure.text}</span>
        <span class="row-share">{pressurePercent !== null ? pressure.text : ""}</span>
      </div>
    </div>
  </Card>

  <HistoryCurve title="内存历史" accent="green" series={historySeries} exportable />
  <HistoryCurve title="内存压力历史" accent="amber" unit="percent100" series={pressureSeries} />
  <HistoryCurve title="交换空间历史" accent="cyan" unit="bytes" series={swapSeries} />
</DetailShell>

<style>
  .muted { color: var(--ink-3); font-size: 11px; }

  .segs {
    display: flex;
    height: 8px;
    border-radius: 4px;
    background: var(--track);
    overflow: hidden;
    margin: 2px 0 6px;
  }

  .seg { display: block; height: 100%; }

  .seg-empty {
    display: flex;
    flex: 1 1 auto;
    align-items: center;
    justify-content: center;
    color: var(--ink-3);
    font-size: 11px;
  }

  .rows {
    display: grid;
    gap: 2px;
  }

  .row {
    display: grid;
    grid-template-columns: 1fr auto 44px;
    align-items: baseline;
    gap: 6px;
    font-size: 11.5px;
    line-height: 1.35;
  }

  .row-label {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--ink-2);
  }

  .row-value { font-variant-numeric: tabular-nums; font-weight: 600; }

  .row-share {
    text-align: right;
    font-size: 11px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }

  .dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    display: inline-block;
    background: var(--ink-3);
  }

  .total {
    display: flex;
    justify-content: space-between;
    margin-top: 6px;
    padding-top: 5px;
    border-top: 1px solid var(--hairline);
  }

  .badge {
    font-size: 11px;
    line-height: 1.4;
    padding: 0 6px;
    border-radius: var(--r-pill);
    font-weight: 600;
    white-space: nowrap;
  }

  .badge.green { background: var(--success-tint); color: var(--success); }
  .badge.amber { background: var(--warning-tint); color: var(--warning); }
  .badge.red { background: var(--danger-tint); color: var(--danger); }
  .badge.neutral { background: var(--fill); color: var(--ink-2); }

  .empty { margin: 6px 0; font-size: 12px; color: var(--ink-3); }
</style>
