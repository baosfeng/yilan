<script lang="ts">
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
  import { onMount } from "svelte";
  import type { MetricsSnapshot } from "../types";
  import { href, navigate, route } from "../router.svelte";
  import { onPanelRefresh } from "../panelKeys";
  import { HISTORY_RANGES, type HistoryRange } from "./api";
  import BatteryHistoryCard from "./BatteryHistoryCard.svelte";
  import { batteryEtaText, batteryPowerText } from "./battery";
  import { procMeta } from "./processMeta";
  import {
    clamp01,
    displaySsid,
    formatHealth,
    memorySegments,
    pressureBadge,
    rankProcesses,
    wifiLabel,
    type SubView,
  } from "./shared";

  /// 系统总览（原型 panel/07-system.html）：关键读数 → GPU/压力/磁盘/内存/CPU/电池/传感器卡 → 电池历史 → 状态带。
  /// 每张卡可点进对应详情（统一路由 ?tab=system&detail=…）；页头导出进历史导出页（范围 / 格式在二级页选定）。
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
  /// 压力卡一行放不下两处单位（原型 mock「1.50 G / 4 G」更短），单位收到末尾：交换 1.61 / 4.29 G。
  const swapCardText = $derived(swapText.replace(/ ([BKMGTP]B?) \/ /, " / "));
  /// 与原型压力卡一致：「内存压力 正常 · 交换 1.50 G / 4 G」（百分比只在内存卡徽标显示）。
  const pressureMetaLine = $derived(`内存压力 ${pressure.text} · 交换 ${swapCardText}`);
  const gpuMemRatio = $derived(
    gpu && gpu.mem_used !== null && gpu.mem_total ? gpu.mem_used / gpu.mem_total : 0,
  );
  const gpuMemText = $derived(
    gpu
      ? `${gpu.mem_used !== null ? formatBytesShort(gpu.mem_used) : "—"} / ${gpu.mem_total !== null ? formatBytesShort(gpu.mem_total) : "—"}`
      : "— / —",
  );
  const gpuMeta = $derived(
    `${gpu?.freq_mhz != null ? `${gpu.freq_mhz} MHz` : "—"} · ${gpu?.temp_c != null ? formatTemp(gpu.temp_c) : "—"}`,
  );
  const diskUsedRatio = $derived(disk && disk.total > 0 ? disk.used / disk.total : 0);
  const diskBusy = $derived(disk?.busy_percent != null ? `${Math.round(disk.busy_percent)}%` : "—");
  const topProc = $derived(rankProcesses(snap?.top_cpu, "cpu", 1)[0] ?? null);
  const topProcText = $derived(
    topProc
      ? `Top ${procMeta(topProc.name).zh} ${topProc.cpu != null ? formatPercent(topProc.cpu) : "—"}`
      : "Top 进程 —",
  );
  const pressureRight = $derived(
    load ? `5m ${formatLoad(load.five)} · 15m ${formatLoad(load.fifteen)}` : "—",
  );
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
  /// 总览一行只放转速数值（原型「风扇 2334 / 2506」）；RPM 单位在传感器详情里。
  const fanText = $derived.by(() => {
    const running = (sensorSnap?.fans ?? []).filter(
      (fan) => fan.rpm !== null && fan.rpm !== undefined && Number.isFinite(fan.rpm),
    );
    return running.length > 0 ? running.map((fan) => String(Math.round(fan.rpm ?? 0))).join(" / ") : "—";
  });

  /// ⌘R 刷新（D1）：重拉电池历史卡（实时读数仍随 metrics 采样更新）。
  let refreshKey = $state(0);
  onMount(() => onPanelRefresh(() => {
    if (route.tab === "system") refreshKey += 1;
  }));

  /// 页头导出：带上当前范围与格式进「历史导出」二级页（目录选择器在导出前弹）。
  let exportRange = $state<HistoryRange>("24h");
  function goExport(format: "csv" | "json") {
    navigate("system", { detail: "history-export", params: { range: exportRange, format } });
  }
  function openDetail(view: SubView, event: MouseEvent) {
    event.preventDefault();
    onOpen(view);
  }
</script>

<div class="rd rd-panel" data-view="panel/system" data-od-id="sy-root">
  <div class="ph-page ph-sys" data-od-id="sy-page">
    <div class="ph-sys-stack" data-testid="system-stack" data-od-id="sy-stack">
      <div class="ph-head" data-od-id="sy-head">
        <h1 class="ph-h1" data-od-id="sy-title">系统</h1>
        <span class="ph-muted">采样 {sampleLabel} · {snap?.process_count ?? "—"} 进程</span>
        <span class="ph-spring"></span>
        <div class="ph-sys-export" data-od-id="sy-export">
          <div class="ph-seg" role="group" aria-label="导出时间范围" data-od-id="sy-export-range">
            {#each HISTORY_RANGES as option (option)}
              <button type="button" aria-pressed={option === exportRange} onclick={() => (exportRange = option)}>{option}</button>
            {/each}
          </div>
          <button type="button" class="ph-btn" data-od-id="sy-export-csv" title="导出历史采样为 CSV（下一步选目录）" onclick={() => goExport("csv")}>CSV</button>
          <button type="button" class="ph-btn" data-od-id="sy-export-json" title="导出历史采样为 JSON（下一步选目录）" onclick={() => goExport("json")}>JSON</button>
        </div>
      </div>

      <section class="ph-card ph-sys-quad" aria-label="关键读数" data-od-id="sy-vitals">
        {#if showCpu}
          <div class="ph-sys-cell" data-od-id="sy-vital-cpu"><span class="k">CPU</span><strong class="v blue">{snap ? formatPercent(snap.cpu) : "—"}</strong></div>
        {/if}
        {#if showGpu}
          <div class="ph-sys-cell" data-od-id="sy-vital-gpu"><span class="k">GPU</span><strong class="v violet">{gpu ? formatPercent(gpu.usage) : "—"}</strong></div>
        {/if}
        {#if showMemory}
          <div class="ph-sys-cell" data-od-id="sy-vital-mem"><span class="k">内存</span><strong class="v green">{snap ? formatPercent(memRatio) : "—"}</strong></div>
        {/if}
        <div class="ph-sys-cell" data-od-id="sy-vital-pressure"><span class="k">负载</span><strong class="v amber">{load ? formatLoad(load.one) : "—"}</strong></div>
      </section>

      <div class="ph-sys-duo">
        {#if showGpu}
          <a class="ph-card ph-sys-card" data-od-id="sy-card-gpu" href={href("system", { detail: "gpu" })} title="打开 GPU 详情" onclick={(event) => openDetail("gpu", event)}>
            <span class="ph-sys-chead"><span class="ph-sys-ctitle violet">GPU</span><span class="ph-muted">{gpu ? `显存 ${formatPercent(gpuMemRatio)}` : "—"}</span></span>
            <span class="ph-sys-tile"><strong class="ph-sys-mini violet">{gpu ? formatPercent(gpu.usage) : "—"}</strong><span class="ph-sys-meta">{gpuMemText}</span></span>
            <span class="ph-sys-bar"><i class="violet" style={`width:${Math.round(clamp01(gpuMemRatio) * 100)}%`}></i></span>
            <span class="ph-sys-meta">{gpuMeta}</span>
          </a>
        {/if}
        <a class="ph-card ph-sys-card" data-od-id="sy-card-pressure" href={href("system", { detail: "pressure" })} title="打开压力详情" onclick={(event) => openDetail("pressure", event)}>
          <span class="ph-sys-chead"><span class="ph-sys-ctitle amber">压力</span><span class="ph-muted">{pressureRight}</span></span>
          <span class="ph-sys-tile"><strong class="ph-sys-mini amber">{load ? formatLoad(load.one) : "—"}</strong><span class="ph-sys-meta" title={topProc ? `Top ${topProc.name} ${topProc.cpu != null ? formatPercent(topProc.cpu) : "—"}` : "Top 进程 —"}>{topProcText}</span></span>
          <span class="ph-sys-meta">{pressureMetaLine}</span>
        </a>
      </div>

      {#if showDisk || showMemory}
        <div class="ph-sys-duo">
          {#if showDisk}
            <a class="ph-card ph-sys-card" data-od-id="sy-card-disk" href={href("system", { detail: "disk" })} title="打开磁盘详情" onclick={(event) => openDetail("disk", event)}>
              <span class="ph-sys-chead"><span class="ph-sys-ctitle cyan">磁盘</span><span class="ph-muted">{disk && disk.iops !== null ? `${formatIops(disk.iops)} IOPS` : "—"}</span></span>
              <span class="ph-sys-pair"><span class="d">↓ {disk ? formatRate(disk.read_bps) : "—"}</span><span class="u">↑ {disk ? formatRate(disk.write_bps) : "—"}</span></span>
              <span class="ph-sys-bar"><i class="cyan" style={`width:${Math.round(clamp01(diskUsedRatio) * 100)}%`}></i></span>
              <span class="ph-sys-meta">容量 {disk ? `${formatBytesShort(disk.used)} / ${formatBytesShort(disk.total)}` : "—"} · 忙碌 {diskBusy}</span>
            </a>
          {/if}
          {#if showMemory}
            <a class="ph-card ph-sys-card" data-od-id="sy-card-memory" href={href("system", { detail: "memory" })} title="打开内存详情" onclick={(event) => openDetail("memory", event)}>
              <span class="ph-sys-chead"><span class="ph-sys-ctitle green">内存</span><span class="ph-sys-badge {pressure.tone}">{pressure.text}{pressurePercent !== null ? ` ${Math.round(pressurePercent)}%` : ""}</span></span>
              <span class="ph-sys-segbar" aria-hidden="true">
                {#if segments}
                  {#each segments as segment (segment.key)}
                    <i style={`width:${(segment.share * 100).toFixed(2)}%;background:${segment.color}`}></i>
                  {/each}
                {/if}
              </span>
              <span class="ph-sys-legend">
                {#each segments ?? [] as segment (segment.key)}
                  <span><i style={`background:${segment.color}`}></i>{segment.label} {formatBytesShort(segment.bytes)}</span>
                {:else}
                  <span><i style="background:var(--ink-3)"></i>四段未采集 —</span>
                {/each}
              </span>
              <span class="ph-sys-meta">交换 {swapText}</span>
            </a>
          {/if}
        </div>
      {/if}

      {#if showCpu}
        <a class="ph-card ph-sys-card" data-od-id="sy-card-cpu" href={href("system", { detail: "cpu" })} title="打开 CPU 详情" onclick={(event) => openDetail("cpu", event)}>
          <span class="ph-sys-chead"><span class="ph-sys-ctitle">CPU</span><span class="ph-muted">{cores.length ? `${cores.length} 核` : "—"}</span></span>
          <span class="ph-sys-cpu-body">
            <strong class="ph-sys-mini blue">{snap ? formatPercent(snap.cpu) : "—"}</strong>
            <svg class="ph-sys-spark" viewBox="0 0 220 30" preserveAspectRatio="none" aria-hidden="true">
              <path d={sparklinePath(cpuHistory, 220, 30)} fill="none" stroke="var(--accent)" stroke-width="1.5" stroke-linejoin="round" stroke-linecap="round" vector-effect="non-scaling-stroke" />
            </svg>
          </span>
          <span class="ph-sys-cores" aria-hidden="true">
            {#each cores as value, i (i)}
              <i style={`--load:${Math.round(clamp01(value) * 100)}%`} title={`核心 ${i}: ${formatPercent(value)}`}></i>
            {:else}
              <span class="ph-sys-meta">每核利用率 —</span>
            {/each}
          </span>
        </a>
      {/if}

      <div class="ph-sys-duo">
        <div class="ph-card ph-sys-card static" aria-label="电池" data-od-id="sy-card-battery">
          <span class="ph-sys-chead"><span class="ph-sys-ctitle green">电池</span><span class="ph-sys-badge {batteryHealth?.health_percent != null ? 'green' : 'neutral'}">健康 {formatHealth(batteryHealth?.health_percent)}</span></span>
          <span class="ph-sys-tile"><strong class="ph-sys-mini green">{battery ? `${battery.percent}%` : "—"}</strong><span class="ph-sys-meta">{batteryEtaText(battery, batteryHealth)}</span></span>
          <span class="ph-sys-kvline"><span>设计 {batteryHealth?.design_capacity_mah != null ? `${batteryHealth.design_capacity_mah} mAh` : "—"}</span><span>满充 {batteryHealth?.max_capacity_mah != null ? `${batteryHealth.max_capacity_mah} mAh` : "—"}</span></span>
          <span class="ph-sys-kvline"><span>循环 {batteryHealth?.cycle_count ?? "—"}</span><span>电压 {batteryHealth?.voltage_mv != null ? (batteryHealth.voltage_mv / 1000).toFixed(2) + " V" : "—"}</span></span>
          <span class="ph-sys-kvline"><span>电流 {batteryHealth?.amperage_ma != null ? (batteryHealth.amperage_ma / 1000).toFixed(2) + " A" : "—"}</span><span>功率 {batteryPowerText(batteryHealth)}</span></span>
        </div>
        {#if showThermal}
          <a class="ph-card ph-sys-card" data-od-id="sy-card-sensors" href={href("system", { detail: "sensors" })} title="打开传感器详情（逐路读数与风扇）" onclick={(event) => openDetail("sensors", event)}>
            <span class="ph-sys-chead"><span class="ph-sys-ctitle amber">传感器</span><span class="ph-muted">{sensorAvailable} / {sensorRows.length} 路</span></span>
            <span class="ph-sys-tile"><strong class="ph-sys-mini amber">{cpuMaxTemp !== null ? formatTemp(cpuMaxTemp) : "—"}</strong><span class="ph-sys-meta">{sensorRows.length > 0 ? "CPU 最高 · 点击看逐路" : "传感器探针不可用"}</span></span>
            <span class="ph-sys-kvline"><span>GPU {gpuMaxTemp !== null ? formatTemp(gpuMaxTemp) : "—"}</span><span>SSD {storageTemp !== null ? formatTemp(storageTemp) : "—"}</span></span>
            <span class="ph-sys-kvline"><span>电池 {batteryTemp !== null ? formatTemp(batteryTemp) : "—"}</span><span>风扇 {fanText}</span></span>
          </a>
        {/if}
      </div>

      {#key refreshKey}<BatteryHistoryCard />{/key}

      <section class="ph-card ph-sys-status" aria-label="状态带" data-testid="status-band" data-od-id="sy-status">
        {#if showThermal}
          <div class="ph-sys-st"><span class="k">温度</span><strong class="v">{thermal && thermal.cpu_temp_c !== null ? formatTemp(thermal.cpu_temp_c) : "—"}</strong></div>
        {/if}
        <div class="ph-sys-st"><span class="k">电量</span><strong class="v">{battery ? `${battery.percent}%` : "—"}</strong></div>
        <div class="ph-sys-st"><span class="k">功耗</span><strong class="v">{thermal && thermal.gpu_power_w !== null ? formatPower(thermal.gpu_power_w) : "—"}</strong></div>
        <div class="ph-sys-st"><span class="k">Wi‑Fi</span><strong class="v" title={wifiLabel(wifi)}>{wifi ? `${displaySsid(wifi)} ${wifi.rssi} dBm` : "—"}</strong></div>
      </section>
    </div>
  </div>
</div>
