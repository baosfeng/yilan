<script lang="ts">
  import { formatLoad, formatPercent, sparklinePath } from "../format";
  import type { MetricsSnapshot } from "../types";
  import { href, navigate } from "../router.svelte";
  import DetailShell from "./DetailShell.svelte";
  import HistoryCurve from "./HistoryCurve.svelte";
  import { clamp01 } from "./shared";

  let {
    snap,
    history = [],
    onBack,
  }: { snap: MetricsSnapshot | null; history?: number[]; onBack: () => void } = $props();

  const cores = $derived(snap?.cpu_per_core ?? []);
  const load = $derived(snap?.load ?? null);
  const historySeries = [{ key: "cpu" as const, label: "总利用率", color: "var(--accent)" }];
  const cpuPct = $derived(snap ? Math.round(snap.cpu * 100) : null);
  const peak = $derived(history.length > 0 ? Math.max(...history) : null);
  const avg = $derived(history.length > 0 ? history.reduce((sum, value) => sum + value, 0) / history.length : null);
  const busiest = $derived.by(() => {
    if (cores.length === 0) return null;
    let index = 0;
    for (let i = 1; i < cores.length; i++) if (cores[i] > cores[index]) index = i;
    return { index, value: cores[index] };
  });
  const peakText = $derived(peak !== null ? formatPercent(peak) : "—");
  const avgText = $derived(avg !== null ? formatPercent(avg) : "—");
  const busiestText = $derived(busiest ? `核心 ${busiest.index} · ${formatPercent(busiest.value)}` : "—");
  const loadLabel = $derived(
    `平均负载 1 分钟 ${load ? formatLoad(load.one) : "—"}、5 分钟 ${load ? formatLoad(load.five) : "—"}、15 分钟 ${load ? formatLoad(load.fifteen) : "—"}，打开压力详情`,
  );

  function openPressure(event: MouseEvent) {
    event.preventDefault();
    navigate("system", { detail: "pressure" });
  }

  function coreLoad(value: number): number {
    return Math.round(clamp01(value) * 100);
  }
</script>

<DetailShell title="CPU 详情" subtitle={cores.length ? `${cores.length} 核` : "—"} {onBack} dataView="system/cpu" anchorPrefix="cpu">
  <section class="sys-card" aria-label="CPU 总利用率" data-od-id="cpu-card-now">
    <div class="sys-chead">
      <span class="sys-ctitle"><i class="sys-dot blue"></i>总利用率</span>
      <span class="sys-meta">当前采样 · 近 48s</span>
    </div>
    <div class="sys-cpu-hero" data-od-id="cpu-hero">
      <div class="sys-cpu-now">
        <strong class="sys-hero t-blue" data-od-id="cpu-hero-now" aria-label={`当前 CPU 总利用率 ${snap ? formatPercent(snap.cpu) : "—"}`}>{cpuPct ?? "—"}{#if cpuPct !== null}<span class="sys-unit">%</span>{/if}</strong>
        <span class="sys-muted">{cores.length ? `${cores.length} 核平均` : "—"} · 1s 采样</span>
      </div>
      <svg class="sys-spark" viewBox="0 0 300 64" preserveAspectRatio="none" aria-hidden="true">
        <path
          d={sparklinePath(history, 300, 64)}
          fill="none"
          stroke="var(--accent)"
          stroke-width="1.6"
          stroke-linejoin="round"
          stroke-linecap="round"
          vector-effect="non-scaling-stroke"
        />
      </svg>
    </div>
    <div class="sys-facts" data-od-id="cpu-facts">
      <div class="sys-fact"><span class="sys-fact-k">48s 峰值</span><span class="sys-fact-v">{peakText}</span></div>
      <div class="sys-fact"><span class="sys-fact-k">48s 均值</span><span class="sys-fact-v">{avgText}</span></div>
      <div class="sys-fact"><span class="sys-fact-k">最忙核心</span><span class="sys-fact-v">{busiestText}</span></div>
    </div>
  </section>

  <a class="sys-loadstrip" data-od-id="cpu-loadstrip" href={href("system", { detail: "pressure" })} aria-label={loadLabel} onclick={openPressure}>
    <span class="sys-loadstrip-t"><i class="sys-dot amber"></i>平均负载</span>
    <span class="sys-loadstrip-cells">
      <span class="sys-loadstrip-cell"><b>{load ? formatLoad(load.one) : "—"}</b><i>1m</i></span>
      <span class="sys-loadstrip-cell"><b>{load ? formatLoad(load.five) : "—"}</b><i>5m</i></span>
      <span class="sys-loadstrip-cell"><b>{load ? formatLoad(load.fifteen) : "—"}</b><i>15m</i></span>
    </span>
    <span class="sys-loadstrip-go">压力详情<svg class="ic" viewBox="0 0 16 16" aria-hidden="true"><path d="m6 3.6 4.4 4.4L6 12.4" /></svg></span>
  </a>

  <HistoryCurve title="CPU 历史" accent="blue" series={historySeries} anchor="cpu-chart-card" rangeAnchor="cpu-chart-range" plotAnchor="cpu-chart-plot" />

  <section class="sys-card" aria-label="每核热力" data-od-id="cpu-card-cores">
    <div class="sys-chead">
      <span class="sys-ctitle"><i class="sys-dot cyan"></i>每核热力</span>
      <span class="sys-meta">当前采样 · {cores.length ? `${cores.length} 核` : "—"}</span>
    </div>
    {#if cores.length === 0}
      <p class="sys-empty">每核利用率 —</p>
    {:else}
      <div class="sys-heat" data-od-id="cpu-heat">
        {#each cores as value, i (i)}
          <div class="sys-tile" data-od-id={i === 0 ? "cpu-tile-0" : i === 9 ? "cpu-tile-9" : undefined} style={`--load:${coreLoad(value)}%`}>
            <span class="sys-tile-idx">核心 {i}</span>
            <strong class="sys-tile-val">{formatPercent(value)}</strong>
          </div>
        {/each}
      </div>
      <div class="sys-heat-foot" data-od-id="cpu-heat-foot">
        <span>{busiest ? `最忙 ${busiestText}` : "最忙核心 —"}</span>
        <span class="sys-ramp">空闲<i style="background:color-mix(in srgb, var(--accent) 14%, var(--card))"></i><i style="background:color-mix(in srgb, var(--accent) 32%, var(--card))"></i><i style="background:color-mix(in srgb, var(--accent) 50%, var(--card))"></i>满载</span>
      </div>
    {/if}
  </section>
</DetailShell>
