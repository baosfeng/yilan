<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import type { MetricsSnapshot } from "./lib/types";
  import { formatPercent } from "./lib/format";
  import SystemPage from "./lib/system/SystemPage.svelte";
  import NetworkPage from "./lib/NetworkPage.svelte";
  import ClipboardPage from "./lib/clipboard/ClipboardPage.svelte";
  import TokenPage from "./lib/token/TokenPage.svelte";
  import BillingPage from "./lib/billing/BillingPage.svelte";
  import { isMockMode, startMockMetrics } from "./lib/mock";
  import SnipOverlay from "./lib/snip/Overlay.svelte";
  import { parseOverlayParams } from "./lib/snip/types";
  import SettingsWindow from "./lib/settings/SettingsWindow.svelte";

  // 覆盖层窗口用同一个前端包：URL 带 ?overlay= 就只渲染截图覆盖层，不挂面板数据流。
  const overlayParams = parseOverlayParams(location.search);

  // 设置是独立窗口（label settings）：同一份前端包，?window=settings 只渲染设置窗口。
  const windowParams = new URLSearchParams(location.search);
  const isSettingsWindow = windowParams.get("window") === "settings";
  const settingsTab = windowParams.get("tab");

  const TABS = [
    { id: "network", label: "网络" },
    { id: "clipboard", label: "剪贴板" },
    { id: "transfer", label: "传送" },
    { id: "billing", label: "额度" },
    { id: "token", label: "Token" },
    { id: "system", label: "系统" },
  ] as const;

  const INITIAL_TABS = ["network", "clipboard", "transfer", "billing", "token", "system"];
const params = new URLSearchParams(location.search);
const queryTab = params.get("tab");
const queryDetail = params.get("detail");
const DETAILS = ["cpu", "gpu", "memory", "disk", "pressure"];
let tab = $state<string>(queryTab && INITIAL_TABS.includes(queryTab) ? queryTab : "network");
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
    if (overlayParams || isSettingsWindow) return;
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
  const currentTab = $derived(TABS.find((t) => t.id === tab));
</script>

{#if isSettingsWindow}
  <SettingsWindow initialTab={settingsTab} />
{:else if overlayParams}
  <SnipOverlay
    sessionId={overlayParams.sessionId}
    displayId={overlayParams.displayId}
    scale={overlayParams.scale}
  />
{:else}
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

  <main class="content" class:flush={tab === "clipboard"}>
    {#if tab === "system"}
      <SystemPage {snap} {cpuHistory} initialDetail={queryDetail && DETAILS.includes(queryDetail) ? (queryDetail as any) : null} />
    {:else if tab === "network"}
      <NetworkPage snap={snap} rxHistory={rxHistory} txHistory={txHistory} />
    {:else if tab === "clipboard"}
      <ClipboardPage />
    {:else if tab === "billing"}
      <BillingPage />
    {:else if tab === "token"}
      <TokenPage />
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
{/if}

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

  /* 剪贴板页自己管滚动与底部 102pt 详情区，不能套外层 padding / 滚动。 */
  .content.flush {
    padding: 0;
    overflow: hidden;
  }

  .muted { color: var(--ink-3); font-size: 11px; }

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
