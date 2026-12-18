<script lang="ts">
  import Card from "../Card.svelte";
  import HistoryCurve from "./HistoryCurve.svelte";
  import HistoryExport from "./HistoryExport.svelte";
  import {
    formatBytesShort,
    formatIops,
    formatLoad,
    formatPercent,
    formatPower,
    formatRate,
    formatTemp,
    sparklinePath,
  } from "../format";
  import type { MetricsSnapshot } from "../types";
  import { batteryEtaText, batteryPowerText } from "./battery";
  import {
    clamp01,
    displaySsid,
    fanSummary,
    formatHealth,
    memorySegments,
    pressureBadge,
    rankProcesses,
    wifiLabel,
    type SubView,
  } from "./shared";

  let {
    snap,
    cpuHistory = [],
    panel = undefined,
    sampleInterval = 1_000,
    onOpen,
  }: {
    snap: MetricsSnapshot | null;
    cpuHistory?: number[];
    /// 设置页 systemMonitor.panel.*：隐藏对应卡片 / 读数，采样本身不停止。
    panel?: { cpu: boolean; gpu: boolean; memory: boolean; disk: boolean; thermal: boolean } | undefined;
    /// 设置页 systemMonitor.sampleInterval（毫秒），只用于页头文字。
    sampleInterval?: number;
    onOpen: (view: SubView) => void;
  } = $props();

  const showCpu = $derived(panel?.cpu ?? true);
  const showGpu = $derived(panel?.gpu ?? true);
  const showMemory = $derived(panel?.memory ?? true);
  const showDisk = $derived(panel?.disk ?? true);
  const showThermal = $derived(panel?.thermal ?? true);
  const sampleLabel = $derived(`${sampleInterval / 1000}s`);

  const gpu = $derived(snap?.gpu ?? null);
  const disk = $derived(snap?.disk ?? null);
  const thermal = $derived(snap?.thermal ?? null);
  const battery = $derived(snap?.battery ?? null);
  const batteryHistorySeries = [{ key: "battery_percent" as const, label: "电量", color: "var(--green)" }];
  const memory = $derived(snap?.memory ?? null);
  const load = $derived(snap?.load ?? null);
  const wifi = $derived(snap?.network?.wifi ?? null);

  const cores = $derived(snap?.cpu_per_core ?? []);
  const memRatio = $derived(snap && snap.mem_total > 0 ? snap.mem_used / snap.mem_total : 0);
  const segments = $derived(memorySegments(memory, snap?.mem_total));
  const pressure = $derived(pressureBadge(memory?.pressure));
  const swapText = $derived(
    memory?.swap_used_bytes != null &&
      memory?.swap_total_bytes != null &&
      memory.swap_total_bytes > 0
      ? `${formatBytesShort(memory.swap_used_bytes)} / ${formatBytesShort(memory.swap_total_bytes)}`
      : "—",
  );
  const pressurePercent = $derived(
    typeof memory?.pressure_percent === "number" && Number.isFinite(memory.pressure_percent)
      ? memory.pressure_percent
      : null,
  );
  const gpuMemRatio = $derived(
    gpu && gpu.mem_used !== null && gpu.mem_total ? gpu.mem_used / gpu.mem_total : 0,
  );
  const diskUsedRatio = $derived(disk && disk.total > 0 ? disk.used / disk.total : 0);
  const topProc = $derived(rankProcesses(snap?.top_cpu, "cpu", 1)[0] ?? null);
  const batteryHealth = $derived(snap?.battery_health ?? null);
  const sensorSnap = $derived(snap?.sensors ?? null);
  const sensorRows = $derived(sensorSnap?.sensors ?? []);
  const sensorAvailable = $derived(
    sensorRows.filter((row) => row.value !== null && row.value !== undefined).length,
  );
  /// 分类最高温：没有读数返回 null（UI「—」）。
  function maxTempOf(category: string): number | null {
    let value: number | null = null;
    for (const row of sensorRows) {
      if (row.category !== category || row.kind !== "temperature" || row.value == null) continue;
      value = value === null ? row.value : Math.max(value, row.value);
    }
    return value;
  }
  const cpuMaxTemp = $derived(maxTempOf("cpu"));
  const gpuMaxTemp = $derived(maxTempOf("gpu"));
  const storageTemp = $derived(maxTempOf("storage"));
  const batteryTemp = $derived(maxTempOf("battery"));
  const fanText = $derived(fanSummary(sensorSnap?.fans));
</script>

<div class="stack" data-testid="system-stack">
  <div class="pagehead">
    <h1>系统</h1>
    <div class="head-tools">
      <span class="muted">采样 {sampleLabel} · {snap?.process_count ?? "—"} 进程</span>
      <HistoryExport />
    </div>
  </div>

  <section class="quad">
    {#if showCpu}
      <div class="cell">
        <span class="cell-label">CPU</span>
        <strong class="cell-value blue">{snap ? formatPercent(snap.cpu) : "—"}</strong>
      </div>
    {/if}
    {#if showGpu}
      <div class="cell">
        <span class="cell-label">GPU</span>
        <strong class="cell-value violet">{gpu ? formatPercent(gpu.usage) : "—"}</strong>
      </div>
    {/if}
    {#if showMemory}
      <div class="cell">
        <span class="cell-label">内存</span>
        <strong class="cell-value green">{snap ? formatPercent(memRatio) : "—"}</strong>
      </div>
    {/if}
    <div class="cell">
      <span class="cell-label">负载</span>
      <strong class="cell-value amber">{load ? formatLoad(load.one) : "—"}</strong>
    </div>
  </section>

  <div class="duo">
    {#if showGpu}
    <Card title="GPU" accent="violet" onclick={() => onOpen("gpu")}>
      {#snippet right()}
        <span class="muted">{gpu ? `显存 ${formatPercent(gpuMemRatio)}` : "—"}</span>
      {/snippet}
      <strong class="mini-hero violet">{gpu ? formatPercent(gpu.usage) : "—"}</strong>
      <div class="bar">
        <span class="fill violet" style={`width:${Math.round(clamp01(gpuMemRatio) * 100)}%`}></span>
      </div>
      <span class="meta">
        {gpu && gpu.mem_used !== null ? formatBytesShort(gpu.mem_used) : "—"} /
        {gpu && gpu.mem_total !== null ? formatBytesShort(gpu.mem_total) : "—"}
      </span>
    </Card>
    {/if}

    <Card title="压力" accent="amber" onclick={() => onOpen("pressure")}>
      {#snippet right()}
        <span class="muted">{load ? `5m ${formatLoad(load.five)}` : "—"}</span>
      {/snippet}
      <strong class="mini-hero amber">{load ? formatLoad(load.one) : "—"}</strong>
      <div class="loadline">
        <span>5m {load ? formatLoad(load.five) : "—"}</span>
        <span>15m {load ? formatLoad(load.fifteen) : "—"}</span>
      </div>
      <span class="meta">
        {#if topProc}
          Top {topProc.name} {formatPercent(topProc.cpu ?? 0)}
        {:else}
          Top 进程 —
        {/if}
      </span>
    </Card>
  </div>

  {#if showDisk || showMemory}
  <div class="duo">
    {#if showDisk}
    <Card title="磁盘" accent="cyan" onclick={() => onOpen("disk")}>
      {#snippet right()}
        <span class="muted">{disk && disk.iops !== null ? `${formatIops(disk.iops)} IOPS` : "—"}</span>
      {/snippet}
      <div class="pair">
        <span class="pair-item blue"><i>↓</i>{disk ? formatRate(disk.read_bps) : "—"}</span>
        <span class="pair-item violet"><i>↑</i>{disk ? formatRate(disk.write_bps) : "—"}</span>
      </div>
      <div class="bar">
        <span class="fill cyan" style={`width:${Math.round(clamp01(diskUsedRatio) * 100)}%`}></span>
      </div>
      <span class="meta">
        容量 {disk ? `${formatBytesShort(disk.used)} / ${formatBytesShort(disk.total)}` : "—"}
      </span>
    </Card>
    {/if}

    {#if showMemory}
    <Card title="内存" accent="green" onclick={() => onOpen("memory")}>
      {#snippet right()}<span class="badge {pressure.tone}">{pressure.text}{pressurePercent !== null ? ` ${Math.round(pressurePercent)}%` : ""}</span>{/snippet}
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
      <div class="legend">
        {#each segments ?? [] as segment (segment.key)}
          <span><i class="dot" style={`background:${segment.color}`}></i>{segment.label} {formatBytesShort(segment.bytes)}</span>
        {:else}
          <span class="meta">四段未采集</span>
        {/each}
      </div>
      <span class="meta">交换 {swapText}</span>
    </Card>
    {/if}
  </div>
  {/if}

  {#if showCpu}
  <Card title="CPU" accent="blue" onclick={() => onOpen("cpu")}>
    {#snippet right()}<span class="muted">{cores.length ? `${cores.length} 核` : "—"}</span>{/snippet}
    <div class="cpu-body">
      <strong class="mini-hero blue">{snap ? formatPercent(snap.cpu) : "—"}</strong>
      <svg class="spark" viewBox="0 0 220 30" preserveAspectRatio="none" aria-hidden="true">
        <path d={sparklinePath(cpuHistory, 220, 30)} fill="none" stroke="var(--blue)" stroke-width="1.5" stroke-linejoin="round" />
      </svg>
    </div>
    <div class="cores">
      {#each cores as value, i (i)}
        <span
          class="core"
          style={`--load:${Math.round(clamp01(value) * 100)}%`}
          title={`核心 ${i}: ${formatPercent(value)}`}
        ></span>
      {:else}
        <span class="meta">每核利用率 —</span>
      {/each}
    </div>
  </Card>
  {/if}

  <div class="duo">
    <Card title="电池" accent="green">
      {#snippet right()}
        <span class="badge {batteryHealth?.health_percent != null ? 'green' : 'neutral'}">
          健康 {formatHealth(batteryHealth?.health_percent)}
        </span>
      {/snippet}
      <strong class="mini-hero green">
        {battery ? `${battery.percent}%` : "—"}{#if battery?.charging}<span class="bolt">⚡</span>{/if}
      </strong>
      <span class="meta">{batteryEtaText(battery, batteryHealth)}</span>
      <div class="kvline">
        <span>设计 {batteryHealth?.design_capacity_mah != null ? `${batteryHealth.design_capacity_mah} mAh` : "—"}</span>
        <span>满充 {batteryHealth?.max_capacity_mah != null ? `${batteryHealth.max_capacity_mah} mAh` : "—"}</span>
      </div>
      <div class="kvline">
        <span>循环 {batteryHealth?.cycle_count ?? "—"}</span>
        <span>电压 {batteryHealth?.voltage_mv != null ? (batteryHealth.voltage_mv / 1000).toFixed(2) + " V" : "—"}</span>
      </div>
      <div class="kvline">
        <span>电流 {batteryHealth?.amperage_ma != null ? (batteryHealth.amperage_ma / 1000).toFixed(2) + " A" : "—"}</span>
        <span>功率 {batteryPowerText(batteryHealth)}</span>
      </div>
    </Card>

    {#if showThermal}
    <Card title="传感器" accent="amber" onclick={() => onOpen("sensors")}>
      {#snippet right()}
        <span class="muted">{sensorAvailable} / {sensorRows.length} 路</span>
      {/snippet}
      <strong class="mini-hero amber">{cpuMaxTemp !== null ? formatTemp(cpuMaxTemp) : "—"}</strong>
      <div class="kvline">
        <span>GPU {gpuMaxTemp !== null ? formatTemp(gpuMaxTemp) : "—"}</span>
        <span>SSD {storageTemp !== null ? formatTemp(storageTemp) : "—"}</span>
      </div>
      <div class="kvline">
        <span>电池 {batteryTemp !== null ? formatTemp(batteryTemp) : "—"}</span>
        <span>风扇 {fanText}</span>
      </div>
      <span class="meta">{sensorRows.length > 0 ? "点击查看逐路读数与风扇" : "传感器探针不可用"}</span>
    </Card>
    {/if}
  </div>

  {#if battery}
    <HistoryCurve title="电池历史" accent="green" unit="percent100" series={batteryHistorySeries} />
  {/if}

  <section class="status" data-testid="status-band">
    {#if showThermal}
    <div class="st">
      <span class="st-label">温度</span>
      <strong class="st-value">{thermal && thermal.cpu_temp_c !== null ? formatTemp(thermal.cpu_temp_c) : "—"}</strong>
    </div>
    {/if}
    <div class="st">
      <span class="st-label">电量</span>
      <strong class="st-value">
        {battery ? `${battery.percent}%` : "—"}{#if battery?.charging}<span class="bolt">⚡</span>{/if}
      </strong>
    </div>
    <div class="st">
      <span class="st-label">功耗</span>
      <strong class="st-value">{thermal && thermal.gpu_power_w !== null ? formatPower(thermal.gpu_power_w) : "—"}</strong>
    </div>
    <div class="st">
      <span class="st-label">Wi-Fi</span>
      <strong class="st-value" title={wifiLabel(wifi)}>{wifi ? `${displaySsid(wifi)} ${wifi.rssi} dBm` : "—"}</strong>
    </div>
  </section>
</div>

<style>
  .stack {
    display: flex;
    flex-direction: column;
  }

  .pagehead {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    margin: 0 0 6px;
  }

  .pagehead h1 { font-size: 14px; margin: 0; font-weight: 650; }

  .head-tools {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 2px;
    min-width: 0;
  }

  .muted { color: var(--ink-3); font-size: 11px; }

  .quad {
    display: grid;
    grid-auto-flow: column;
    grid-auto-columns: 1fr;
    gap: 8px;
    margin-bottom: 6px;
  }

  .cell {
    background: var(--card);
    border: 1px solid var(--line);
    border-radius: 11px;
    padding: 5px 10px;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }

  .cell-label { color: var(--ink-3); font-size: 11px; line-height: 1.25; }

  .cell-value {
    font-size: 18px;
    font-weight: 650;
    letter-spacing: -0.02em;
    line-height: 1.2;
    font-variant-numeric: tabular-nums;
  }

  .duo {
    display: grid;
    grid-auto-flow: column;
    grid-auto-columns: 1fr;
    column-gap: 8px;
    align-items: stretch;
  }

  .mini-hero {
    display: block;
    font-size: 18px;
    font-weight: 650;
    letter-spacing: -0.02em;
    line-height: 1.15;
    font-variant-numeric: tabular-nums;
  }

  .bar {
    height: 6px;
    border-radius: 3px;
    background: rgba(15, 23, 42, 0.08);
    overflow: hidden;
    margin: 4px 0;
  }

  .fill {
    display: block;
    height: 100%;
    border-radius: 3px;
    transition: width 0.4s ease;
  }

  .fill.violet { background: var(--violet); }
  .fill.cyan { background: var(--cyan); }

  .meta {
    display: block;
    color: var(--ink-2);
    font-size: 10px;
    line-height: 1.35;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .loadline {
    display: flex;
    gap: 10px;
    font-size: 10px;
    color: var(--ink-2);
    font-variant-numeric: tabular-nums;
    line-height: 1.35;
  }

  .pair {
    display: flex;
    justify-content: space-between;
    gap: 8px;
    font-size: 12px;
    font-variant-numeric: tabular-nums;
  }

  .pair-item {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .pair-item i { font-style: normal; font-size: 11px; }

  .blue { color: var(--blue); }
  .violet { color: var(--violet); }
  .green { color: var(--green); }
  .amber { color: var(--amber); }
  .cyan { color: var(--cyan); }

  .segs {
    display: flex;
    height: 8px;
    border-radius: 4px;
    background: rgba(15, 23, 42, 0.08);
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
    font-size: 9px;
  }

  .legend {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 1px 8px;
    font-size: 10px;
    color: var(--ink-2);
  }

  .legend span {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    display: inline-block;
    flex: 0 0 auto;
    background: var(--ink-3);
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

  .cpu-body {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .spark { flex: 1 1 auto; height: 30px; min-width: 0; }

  .cores {
    display: flex;
    gap: 3px;
    margin-top: 5px;
    height: 12px;
    align-items: flex-end;
  }

  .core {
    flex: 1 1 0;
    height: 100%;
    border-radius: 2px;
    background: color-mix(in srgb, var(--blue) var(--load), rgba(15, 23, 42, 0.08));
  }

  .status {
    display: grid;
    grid-auto-flow: column;
    grid-auto-columns: 1fr;
    gap: 8px;
    background: var(--card);
    border: 1px solid var(--line);
    border-radius: 12px;
    padding: 5px 12px;
    margin-bottom: 0;
  }

  .st {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }

  .st-label { font-size: 10px; color: var(--ink-3); }

  .st-value {
    font-size: 12px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .bolt { font-size: 10px; margin-left: 2px; }

  .kvline {
    display: flex;
    justify-content: space-between;
    gap: 8px;
    font-size: 10px;
    color: var(--ink-2);
    font-variant-numeric: tabular-nums;
    line-height: 1.4;
    white-space: nowrap;
    overflow: hidden;
  }
</style>
