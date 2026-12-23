<script lang="ts">
  import { formatBytesShort, formatPercent } from "../format";
  import type { MetricsSnapshot } from "../types";
  import DetailShell from "./DetailShell.svelte";
  import { clamp01 } from "./shared";

  let { snap, onBack }: { snap: MetricsSnapshot | null; onBack: () => void } = $props();

  const gpu = $derived(snap?.gpu ?? null);
  const power = $derived(snap?.thermal?.gpu_power_w ?? null);
  const memRatio = $derived(
    gpu && gpu.mem_used !== null && gpu.mem_total ? gpu.mem_used / gpu.mem_total : 0,
  );
  const usagePct = $derived(gpu ? Math.round(clamp01(gpu.usage) * 100) : null);
  const memPct = $derived(gpu && gpu.mem_used !== null && gpu.mem_total ? Math.round(clamp01(memRatio) * 100) : null);
  const memFree = $derived(gpu && gpu.mem_used !== null && gpu.mem_total !== null ? gpu.mem_total - gpu.mem_used : null);
  function statOf(value: number | null | undefined, unit: string, digits = 0): { value: string; unit: string } {
    if (value === null || value === undefined || !Number.isFinite(value)) return { value: "—", unit: "" };
    return { value: digits > 0 ? value.toFixed(digits) : String(Math.round(value)), unit };
  }
  const freq = $derived(statOf(gpu?.freq_mhz, "MHz"));
  const temp = $derived(statOf(gpu?.temp_c, "°C"));
  const watts = $derived(statOf(power, "W", 1));
</script>

<DetailShell title="GPU 详情" subtitle={gpu ? "IOAccelerator" : "—"} {onBack} dataView="system/gpu" anchorPrefix="gpu">
  <section class="sys-card" aria-label="GPU 利用率" data-od-id="gpu-card-util">
    <div class="sys-chead">
      <span class="sys-ctitle"><i class="sys-dot violet"></i>利用率</span>
      <span class="sys-meta">{gpu ? "当前采样 · 1s 窗口" : "无数据"}</span>
    </div>
    <div class="sys-hero-row" data-od-id="gpu-hero-row">
      <strong class="sys-hero t-violet" aria-label={`当前 GPU 利用率 ${gpu ? formatPercent(gpu.usage) : "—"}`}>{usagePct ?? "—"}{#if usagePct !== null}<span class="sys-unit">%</span>{/if}</strong>
      <div class="sys-track" role="progressbar" aria-label="GPU 利用率" aria-valuemin="0" aria-valuemax="100" aria-valuenow={usagePct ?? 0}>
        <span class="sys-fill violet" style={`width:${usagePct ?? 0}%`}></span>
      </div>
    </div>
  </section>

  <section class="sys-card" aria-label="GPU 显存" data-od-id="gpu-card-mem">
    <div class="sys-chead">
      <span class="sys-ctitle"><i class="sys-dot cyan"></i>显存</span>
      <span class="sys-meta">已用占比 {memPct !== null ? `${memPct}%` : "—"}</span>
    </div>
    <div class="sys-memline" data-od-id="gpu-memline">
      <strong class="sys-hero-sm t-cyan">{gpu && gpu.mem_used !== null ? formatBytesShort(gpu.mem_used) : "—"}</strong>
      <span class="sys-muted">/ {gpu && gpu.mem_total !== null ? formatBytesShort(gpu.mem_total) : "—"}</span>
      <span class="sys-muted" style="margin-left:auto">余 {memFree !== null ? formatBytesShort(memFree) : "—"}</span>
    </div>
    <div class="sys-track" role="progressbar" aria-label="GPU 显存已用占比" aria-valuemin="0" aria-valuemax="100" aria-valuenow={memPct ?? 0}>
      <span class="sys-fill cyan" style={`width:${memPct ?? 0}%`}></span>
    </div>
  </section>

  <section class="sys-card" aria-label="GPU 运行状态" data-od-id="gpu-card-stats">
    <div class="sys-chead">
      <span class="sys-ctitle"><i class="sys-dot amber"></i>运行状态</span>
      <span class="sys-meta">{gpu ? "IOReport · SMC" : "无数据"}</span>
    </div>
    <div class="sys-stats" data-od-id="gpu-stats">
      <div class="sys-stat" data-od-id="gpu-stat-0"><span class="sys-stat-label">频率</span><strong class="sys-stat-value">{freq.value}{#if freq.unit}<small>{freq.unit}</small>{/if}</strong></div>
      <div class="sys-stat" data-od-id="gpu-stat-1"><span class="sys-stat-label">温度</span><strong class="sys-stat-value">{temp.value}{#if temp.unit}<small>{temp.unit}</small>{/if}</strong></div>
      <div class="sys-stat" data-od-id="gpu-stat-2"><span class="sys-stat-label">功率</span><strong class="sys-stat-value">{watts.value}{#if watts.unit}<small>{watts.unit}</small>{/if}</strong></div>
    </div>
  </section>

  <p class="sys-note" data-od-id="gpu-note">数据源：<b>IOAccelerator</b> 提供利用率与显存；频率来自 <b>IOReport</b>，温度与功率来自 <b>SMC</b>。读不到时显示「—」。</p>
</DetailShell>
