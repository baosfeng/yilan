<script lang="ts">
  import Card from "../Card.svelte";
  import { formatBytesShort, formatPercent } from "../format";
  import type { MetricsSnapshot } from "../types";
  import DetailShell from "./DetailShell.svelte";
  import HistoryCurve from "./HistoryCurve.svelte";
  import { memorySegments, pressureBadge } from "./shared";

  let { snap, onBack }: { snap: MetricsSnapshot | null; onBack: () => void } = $props();

  const memory = $derived(snap?.memory ?? null);
  const historySeries = [{ key: "mem_ratio" as const, label: "内存占比", color: "var(--green)" }];
  const pressureSeries = [{ key: "pressure_pct" as const, label: "内存压力", color: "var(--amber)" }];
  const swapSeries = [
    { key: "swap_used" as const, label: "已用", color: "var(--green)" },
    { key: "swap_total" as const, label: "总量", color: "var(--violet)" },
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
    height: 14px;
    border-radius: 7px;
    background: rgba(15, 23, 42, 0.08);
    overflow: hidden;
    margin: 2px 0 10px;
  }

  .seg { display: block; height: 100%; }

  .seg-empty {
    display: flex;
    flex: 1 1 auto;
    align-items: center;
    justify-content: center;
    color: var(--ink-3);
    font-size: 10px;
  }

  .rows {
    display: grid;
    gap: 3px;
  }

  .row {
    display: grid;
    grid-template-columns: 1fr auto 44px;
    align-items: baseline;
    gap: 8px;
    font-size: 12px;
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
    margin-top: 8px;
    padding-top: 6px;
    border-top: 1px solid var(--line);
  }

  .badge {
    font-size: 10px;
    line-height: 1.5;
    padding: 0 7px;
    border-radius: 999px;
    font-weight: 600;
  }

  .badge.green { background: color-mix(in srgb, var(--green) 14%, transparent); color: var(--green); }
  .badge.amber { background: color-mix(in srgb, var(--amber) 16%, transparent); color: var(--amber); }
  .badge.red { background: color-mix(in srgb, var(--red) 14%, transparent); color: var(--red); }
  .badge.neutral { background: rgba(15, 23, 42, 0.06); color: var(--ink-2); }

  .empty { margin: 6px 0; font-size: 12px; color: var(--ink-3); }
</style>
