<script lang="ts">
  import Card from "../Card.svelte";
  import { formatBytesShort, formatPercent, formatPower, formatTemp } from "../format";
  import type { MetricsSnapshot } from "../types";
  import DetailShell from "./DetailShell.svelte";
  import { clamp01 } from "./shared";

  let { snap, onBack }: { snap: MetricsSnapshot | null; onBack: () => void } = $props();

  const gpu = $derived(snap?.gpu ?? null);
  const power = $derived(snap?.thermal?.gpu_power_w ?? null);
  const memRatio = $derived(
    gpu && gpu.mem_used !== null && gpu.mem_total ? gpu.mem_used / gpu.mem_total : 0,
  );
  const freqText = $derived(gpu?.freq_mhz != null ? `${gpu.freq_mhz} MHz` : "—");
  const tempText = $derived(gpu?.temp_c != null ? formatTemp(gpu.temp_c) : "—");
  const powerText = $derived(power != null ? formatPower(power) : "—");
</script>

<DetailShell title="GPU 详情" subtitle={gpu ? "IOAccelerator" : "—"} {onBack}>
  <Card title="利用率" accent="violet">
    {#snippet right()}<span class="muted">{gpu ? "当前采样" : "无数据"}</span>{/snippet}
    <div class="hero-row">
      <strong class="hero violet">{gpu ? formatPercent(gpu.usage) : "—"}</strong>
      <div class="track">
        <span class="fill violet" style={`width:${gpu ? Math.round(clamp01(gpu.usage) * 100) : 0}%`}></span>
      </div>
    </div>
  </Card>

  <Card title="显存" accent="cyan">
    {#snippet right()}<span class="muted">{gpu ? formatPercent(memRatio) : "—"}</span>{/snippet}
    <div class="memline">
      <strong class="mem-value cyan">{gpu && gpu.mem_used !== null ? formatBytesShort(gpu.mem_used) : "—"}</strong>
      <span class="muted">{gpu && gpu.mem_total !== null ? ` / ${formatBytesShort(gpu.mem_total)}` : " / —"}</span>
    </div>
    <div class="track">
      <span class="fill cyan" style={`width:${Math.round(clamp01(memRatio) * 100)}%`}></span>
    </div>
  </Card>

  <Card title="运行状态" accent="amber">
    {#snippet right()}<span class="muted">{gpu ? "IOReport · SMC" : "无数据"}</span>{/snippet}
    <div class="stats">
      <div class="stat">
        <span class="stat-label">频率</span>
        <strong class="stat-value">{freqText}</strong>
      </div>
      <div class="stat">
        <span class="stat-label">温度</span>
        <strong class="stat-value">{tempText}</strong>
      </div>
      <div class="stat">
        <span class="stat-label">功率</span>
        <strong class="stat-value">{powerText}</strong>
      </div>
    </div>
  </Card>
</DetailShell>

<style>
  .muted { color: var(--ink-3); font-size: 11px; }
  .violet { color: var(--purple); }
  .cyan { color: var(--teal); }

  .stats {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 14px;
  }

  .stat {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }

  .stat-label { font-size: 11px; color: var(--ink-2); }

  .stat-value {
    font-family: var(--font-num);
    font-size: 20px;
    font-weight: 680;
    letter-spacing: -0.02em;
    line-height: 1.15;
    font-variant-numeric: tabular-nums;
  }

  .hero-row {
    display: flex;
    align-items: center;
    gap: 14px;
  }

  .hero {
    font-family: var(--font-num);
    font-size: 28px;
    font-weight: 680;
    letter-spacing: -0.03em;
    line-height: 1;
    min-width: 78px;
    font-variant-numeric: tabular-nums;
  }

  .track {
    flex: 1 1 auto;
    height: 10px;
    border-radius: 5px;
    background: var(--track);
    overflow: hidden;
  }

  .fill {
    display: block;
    height: 100%;
    border-radius: 5px;
    transition: width var(--dur) var(--ease);
  }

  .fill.violet { background: var(--purple-fill); }
  .fill.cyan { background: var(--teal-fill); }

  .memline {
    display: flex;
    align-items: baseline;
    gap: 4px;
    margin-bottom: 6px;
  }

  .mem-value {
    font-family: var(--font-num);
    font-size: 22px;
    font-weight: 680;
    font-variant-numeric: tabular-nums;
    letter-spacing: -0.02em;
  }
</style>
