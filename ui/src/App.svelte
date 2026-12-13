<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import type { MetricsSnapshot } from "./lib/types";
  import { formatBytesShort, formatPercent } from "./lib/format";
  import Card from "./lib/Card.svelte";
  import NetworkPage from "./lib/NetworkPage.svelte";
  import { isMockMode, startMockMetrics } from "./lib/mock";

  const TABS = [
    { id: "network", label: "网络" },
    { id: "clipboard", label: "剪贴板" },
    { id: "transfer", label: "传送" },
    { id: "billing", label: "额度" },
    { id: "token", label: "Token" },
    { id: "system", label: "系统" },
  ] as const;

  let tab = $state<string>("system");
  let snap = $state<MetricsSnapshot | null>(null);
  let cpuHistory = $state<number[]>([]);
  let rxHistory = $state<number[]>([]);
  let txHistory = $state<number[]>([]);

  function pushHistory(values: number[], value: number): number[] {
    const next = [...values, value];
    return next.length > 48 ? next.slice(-48) : next;
  }

  /// 真实 tick 与 DEV mock 走同一条落数据路径。
  function applyTick(next: MetricsSnapshot) {
    snap = next;
    cpuHistory = pushHistory(cpuHistory, next.cpu);
    if (next.network) {
      rxHistory = pushHistory(rxHistory, next.network.rx_rate);
      txHistory = pushHistory(txHistory, next.network.tx_rate);
    }
  }

  onMount(() => {
    if (isMockMode) return startMockMetrics(applyTick);
    let stop: (() => void) | undefined;
    let disposed = false;
    listen<MetricsSnapshot>("metrics:tick", (event) => applyTick(event.payload)).then((un) => {
      if (disposed) un();
      else stop = un;
    });
    return () => {
      disposed = true;
      stop?.();
    };
  });

  const memRatio = $derived(snap && snap.mem_total > 0 ? snap.mem_used / snap.mem_total : 0);
  const coreRatio = $derived(snap ? snap.cpu_per_core : []);

  function sparkline(values: number[], w: number, h: number): string {
    if (values.length < 2) return "";
    return values
      .map((v, i) => {
        const x = (i / (values.length - 1)) * w;
        const y = h - Math.min(1, Math.max(0, v)) * (h - 2) - 1;
        return `${i === 0 ? "M" : "L"}${x.toFixed(2)},${y.toFixed(2)}`;
      })
      .join(" ");
  }

  const currentTab = $derived(TABS.find((t) => t.id === tab));
</script>

<div class="panel">
  <header class="tabs">
    {#each TABS as item (item.id)}
      <button
        class="tab"
        class:active={tab === item.id}
        onclick={() => (tab = item.id)}
      >{item.label}</button>
    {/each}
  </header>

  <main class="content">
    {#if tab === "system"}
      <div class="pagehead">
        <h1>系统</h1>
        <span class="muted">采样 1s · {snap?.process_count ?? "—"} 进程</span>
      </div>

      <section class="quad">
        <div class="cell">
          <span class="cell-label">CPU</span>
          <strong class="cell-value blue">{snap ? formatPercent(snap.cpu) : "—"}</strong>
        </div>
        <div class="cell">
          <span class="cell-label">GPU</span>
          <strong class="cell-value violet">—</strong>
        </div>
        <div class="cell">
          <span class="cell-label">内存</span>
          <strong class="cell-value green">{snap ? formatPercent(memRatio) : "—"}</strong>
        </div>
        <div class="cell">
          <span class="cell-label">负载</span>
          <strong class="cell-value amber">—</strong>
        </div>
      </section>

      <Card title="CPU" accent="blue">
        {#snippet right()}
          <span class="muted">{coreRatio.length ? `${coreRatio.length} 核` : "—"}</span>
        {/snippet}
        <div class="cpu-body">
          <strong class="hero blue">{snap ? formatPercent(snap.cpu) : "—"}</strong>
          <svg class="spark" viewBox="0 0 220 48" preserveAspectRatio="none">
            <path d={sparkline(cpuHistory, 220, 48)} fill="none" stroke="var(--blue)" stroke-width="1.5" />
          </svg>
        </div>
        <div class="cores">
          {#each coreRatio as value, i (i)}
            <span class="core" style={`--load:${Math.round(value * 100)}%`} title={`核心 ${i}: ${formatPercent(value)}`}></span>
          {/each}
        </div>
      </Card>

      <Card title="内存" accent="green">
        {#snippet right()}
          <span class="muted">{snap ? `${formatBytesShort(snap.mem_used)} / ${formatBytesShort(snap.mem_total)}` : "—"}</span>
        {/snippet}
        <div class="membar">
          <span class="mem-used" style={`width:${Math.round(memRatio * 100)}%`}></span>
        </div>
        <div class="legend">
          <span><i class="dot green"></i>已用 {snap ? formatBytesShort(snap.mem_used) : "—"}</span>
          <span><i class="dot track"></i>可用 {snap ? formatBytesShort(snap.mem_total - snap.mem_used) : "—"}</span>
        </div>
      </Card>
    {:else if tab === "network"}
      <NetworkPage snap={snap} rxHistory={rxHistory} txHistory={txHistory} />
    {:else}
      <div class="placeholder">
        <h2>{currentTab?.label}</h2>
        <p>该页正在从 Swift 版本迁移。系统页已接通真实采样，可作为后续页面的骨架参照。</p>
      </div>
    {/if}
  </main>

  <footer class="band">
    <span>CPU {snap ? formatPercent(snap.cpu) : "—"} · 内存 {snap ? formatPercent(memRatio) : "—"}</span>
    <span class="muted">v0.1.0 · 采样中</span>
  </footer>
</div>

<style>
  .panel {
    height: 100vh;
    display: flex;
    flex-direction: column;
    background: var(--bg);
    border: 1px solid rgba(15, 23, 42, 0.08);
    border-radius: 16px;
    overflow: hidden;
    backdrop-filter: blur(24px) saturate(180%);
    box-shadow: 0 18px 48px rgba(15, 23, 42, 0.18);
  }

  .tabs {
    flex: 0 0 auto;
    display: flex;
    gap: 1px;
    align-items: center;
    height: 38px;
    padding: 0 8px;
    border-bottom: 1px solid var(--line);
  }

  .tab {
    appearance: none;
    border: 0;
    background: transparent;
    color: var(--ink-2);
    font: inherit;
    font-size: 12px;
    padding: 4px 10px;
    border-radius: 7px;
    cursor: default;
  }

  .tab.active {
    background: var(--card);
    color: var(--blue);
    font-weight: 600;
    box-shadow: 0 1px 2px rgba(15, 23, 42, 0.08);
  }

  .content {
    flex: 1 1 auto;
    overflow-y: auto;
    padding: 10px 14px 12px;
  }

  .content::-webkit-scrollbar { width: 0; }

  .pagehead {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    margin: 2px 0 8px;
  }

  .pagehead h1 { font-size: 14px; margin: 0; font-weight: 650; }

  .muted { color: var(--ink-3); font-size: 11px; }

  .quad {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 8px;
    margin-bottom: 8px;
  }

  .cell {
    background: var(--card);
    border: 1px solid var(--line);
    border-radius: 11px;
    padding: 8px 10px;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .cell-label { color: var(--ink-3); font-size: 11px; }
  .cell-value { font-size: 20px; font-weight: 650; letter-spacing: -0.02em; }

  .blue { color: var(--blue); }
  .violet { color: var(--violet); }
  .green { color: var(--green); }
  .amber { color: var(--amber); }

  .dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    display: inline-block;
    background: var(--ink-3);
  }

  .dot.track { background: rgba(15, 23, 42, 0.12); }

  .cpu-body {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .hero { font-size: 26px; font-weight: 680; letter-spacing: -0.03em; }

  .spark { flex: 1 1 auto; height: 44px; min-width: 0; }

  .cores {
    display: flex;
    gap: 3px;
    margin-top: 8px;
    height: 16px;
    align-items: flex-end;
  }

  .core {
    flex: 1 1 0;
    border-radius: 2px;
    background: color-mix(in srgb, var(--blue) var(--load), rgba(15, 23, 42, 0.08));
    height: 100%;
  }

  .membar {
    height: 8px;
    border-radius: 4px;
    background: rgba(15, 23, 42, 0.08);
    overflow: hidden;
    margin: 6px 0 8px;
  }

  .mem-used {
    display: block;
    height: 100%;
    background: var(--green);
    border-radius: 4px;
    transition: width 0.4s ease;
  }

  .legend {
    display: flex;
    gap: 14px;
    font-size: 11px;
    color: var(--ink-2);
    align-items: center;
  }

  .legend span { display: inline-flex; align-items: center; gap: 5px; }

  .placeholder {
    padding: 40px 12px;
    text-align: center;
    color: var(--ink-2);
  }

  .placeholder h2 { font-size: 14px; margin: 0 0 6px; }
  .placeholder p { font-size: 12px; color: var(--ink-3); margin: 0; line-height: 1.6; }

  .band {
    flex: 0 0 auto;
    height: 36px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0 14px;
    border-top: 1px solid var(--line);
    background: rgba(255, 255, 255, 0.5);
    font-size: 11px;
    color: var(--ink-2);
  }
</style>
