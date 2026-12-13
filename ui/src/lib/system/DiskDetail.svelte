<script lang="ts">
  import Card from "../Card.svelte";
  import { formatBytesShort, formatIops, formatPercent, formatRate, sparklinePath } from "../format";
  import type { MetricsSnapshot } from "../types";
  import DetailShell from "./DetailShell.svelte";
  import { clamp01 } from "./shared";

  let {
    snap,
    readHistory = [],
    writeHistory = [],
    onBack,
  }: {
    snap: MetricsSnapshot | null;
    readHistory?: number[];
    writeHistory?: number[];
    onBack: () => void;
  } = $props();

  const disk = $derived(snap?.disk ?? null);
  const usedRatio = $derived(disk && disk.total > 0 ? disk.used / disk.total : 0);
  /// 读写共用同一上限，两条线的相对高低才有意义。
  const peak = $derived(Math.max(1, ...readHistory, ...writeHistory));
</script>

<DetailShell title="磁盘详情" subtitle={disk ? "IOBlockStorageDriver" : "—"} {onBack}>
  <Card title="读写速率" accent="blue">
    {#snippet right()}<span class="muted">{disk && disk.iops !== null ? `${formatIops(disk.iops)} IOPS` : "IOPS —"}</span>{/snippet}
    <div class="rates">
      <div class="rate">
        <span class="rate-label"><i class="blue">↓</i>读</span>
        <strong class="rate-value blue">{disk ? formatRate(disk.read_bps) : "—"}</strong>
      </div>
      <div class="rate">
        <span class="rate-label"><i class="violet">↑</i>写</span>
        <strong class="rate-value violet">{disk ? formatRate(disk.write_bps) : "—"}</strong>
      </div>
    </div>
    <svg class="spark" viewBox="0 0 420 48" preserveAspectRatio="none" aria-hidden="true">
      <path d={sparklinePath(readHistory, 420, 48, peak)} fill="none" stroke="var(--blue)" stroke-width="1.4" stroke-linejoin="round" />
      <path d={sparklinePath(writeHistory, 420, 48, peak)} fill="none" stroke="var(--violet)" stroke-width="1.4" stroke-linejoin="round" opacity="0.75" />
    </svg>
  </Card>

  <Card title="容量" accent="cyan">
    {#snippet right()}<span class="muted">{disk ? formatPercent(usedRatio) : "—"}</span>{/snippet}
    <div class="caprow">
      <strong class="cap-value">{disk ? formatBytesShort(disk.used) : "—"}</strong>
      <span class="muted">{disk ? ` / ${formatBytesShort(disk.total)}` : " / —"}</span>
      <span class="muted cap-free">{disk ? `可用 ${formatBytesShort(disk.total - disk.used)}` : "—"}</span>
    </div>
    <div class="track">
      <span class="fill" style={`width:${Math.round(clamp01(usedRatio) * 100)}%`}></span>
    </div>
  </Card>
</DetailShell>

<style>
  .muted { color: var(--ink-3); font-size: 11px; }
  .blue { color: var(--blue); }
  .violet { color: var(--violet); }

  .rates {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 14px;
    margin-bottom: 4px;
  }

  .rate { display: flex; flex-direction: column; gap: 0; min-width: 0; }

  .rate-label {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 11px;
    color: var(--ink-2);
  }

  .rate-label i { font-style: normal; }

  .rate-value {
    font-size: 19px;
    font-weight: 650;
    letter-spacing: -0.02em;
    line-height: 1.15;
    font-variant-numeric: tabular-nums;
  }

  .spark {
    width: 100%;
    height: 62px;
    display: block;
    margin-top: 4px;
  }

  .caprow {
    display: flex;
    align-items: baseline;
    gap: 4px;
    margin-bottom: 6px;
  }

  .cap-value {
    font-size: 20px;
    font-weight: 650;
    font-variant-numeric: tabular-nums;
    letter-spacing: -0.02em;
  }

  .cap-free { margin-left: auto; }

  .track {
    height: 10px;
    border-radius: 5px;
    background: rgba(15, 23, 42, 0.08);
    overflow: hidden;
  }

  .fill {
    display: block;
    height: 100%;
    border-radius: 5px;
    background: var(--cyan);
  }
</style>
