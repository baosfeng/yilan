<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import type { MetricsSnapshot } from "./lib/types";
  import { formatPercent } from "./lib/format";
  import SystemPage from "./lib/system/SystemPage.svelte";
  import NetworkPage from "./lib/NetworkPage.svelte";
  import ClipboardPage from "./lib/clipboard/ClipboardPage.svelte";
  import SnipPage from "./lib/snip/SnipPage.svelte";
  import TokenPage from "./lib/token/TokenPage.svelte";
  import BillingPage from "./lib/billing/BillingPage.svelte";
  import { isMockMode, startMockMetrics } from "./lib/mock";
  import SnipOverlay from "./lib/snip/Overlay.svelte";
  import { parseOverlayParams } from "./lib/snip/types";
  import SettingsWindow from "./lib/settings/SettingsWindow.svelte";
  import { settingsGet } from "./lib/settings/api";
  import { PANEL_TABS } from "./lib/settings/defaults";
  import { resolvePanelTabs } from "./lib/settings/panelOrder";
  import { clampScrollTop, smoothScrollFrame, wheelScrollDelta } from "./lib/scrollSmoothing";
  import { applyColorScheme, watchSystemScheme } from "./lib/settings/theme";
  import { panelStartDrag } from "./lib/panel";
  import type { Settings, SmoothingSettings } from "./lib/settings/types";

  // 覆盖层窗口用同一个前端包：URL 带 ?overlay= 就只渲染截图覆盖层，不挂面板数据流。
  const overlayParams = parseOverlayParams(location.search);

  // 设置是独立窗口（label settings）：同一份前端包，?window=settings 只渲染设置窗口。
  const windowParams = new URLSearchParams(location.search);
  const isSettingsWindow = windowParams.get("window") === "settings";
  const settingsTab = windowParams.get("tab");

  /// 默认顺序与文案来自 settings/defaults（与 core DEFAULT_PANEL_TABS 同步）；
  /// 实际渲染顺序由 settings.order.panelTabs 经 resolvePanelTabs 决定（遗漏页追加在末尾）。
  const TABS = PANEL_TABS;

  /// 页签即面板入口全集：transfer（局域网互传）M7 已取消，不再进面板。
  const TAB_IDS: string[] = TABS.map((item) => item.id);
  const params = new URLSearchParams(location.search);
  const queryTab = params.get("tab");
  const queryDetail = params.get("detail");
  const DETAILS = ["cpu", "gpu", "memory", "disk", "pressure", "sensors"];
  let tab = $state<string>(queryTab && TAB_IDS.includes(queryTab) ? queryTab : "network");
  let snap = $state<MetricsSnapshot | null>(null);
  /// 面板显示项：系统页按 systemMonitor.panel.* 过滤卡片；改设置后由 settings:changed 刷新。
  let panelSettings = $state<Settings | null>(null);
  let cpuHistory = $state<number[]>([]);
  let rxHistory = $state<number[]>([]);
  let txHistory = $state<number[]>([]);
  let contentEl = $state<HTMLElement | null>(null);

  const DEFAULT_SMOOTHING: SmoothingSettings = { enabled: false, speedGain: 1, duration: 300, minStep: 0.5, reverse: false };
  const panelTabs = $derived(resolvePanelTabs(panelSettings?.settings.order.panelTabs, TABS));
  const smoothing = $derived(panelSettings?.scroll.smoothing ?? DEFAULT_SMOOTHING);

  /// 主题：主面板与设置窗口共用 appearance.theme（system 跟随系统媒体查询，旧主题值按浅色）。
  $effect(() => {
    if (panelSettings) applyColorScheme(panelSettings.appearance.theme);
  });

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
    let disposed = false;
    const stopTheme = watchSystemScheme(() => {
      if (panelSettings) applyColorScheme(panelSettings.appearance.theme);
    });
    settingsGet()
      .then((next) => {
        if (!disposed) panelSettings = next;
      })
      .catch(() => {});
    let offSettings: (() => void) | undefined;
    if (!isMockMode) {
      listen("settings:changed", () => {
        settingsGet()
          .then((next) => {
            if (!disposed) panelSettings = next;
          })
          .catch(() => {});
      })
        .then((un) => {
          if (disposed) un();
          else offSettings = un;
        })
        .catch(() => {});
    }
    if (isMockMode) {
      const stopMock = startMockMetrics(applyTick);
      return () => {
        disposed = true;
        stopMock?.();
        stopTheme();
      };
    }
    let stop: (() => void) | undefined;
    listen<MetricsSnapshot>("metrics:tick", (event) => applyTick(event.payload)).then((un) => {
      if (disposed) un();
      else stop = un;
    });
    return () => {
      disposed = true;
      stop?.();
      offSettings?.();
      stopTheme();
    };
  });

  /// 面板拖动（M16.4 · G13）：按住顶部页签栏空白处拖动；页签按钮点击不受影响。
  function startPanelDrag(event: MouseEvent): void {
    if (event.button !== 0) return;
    if (event.target instanceof Element && event.target.closest("button")) return;
    void panelStartDrag();
  }

  const memRatio = $derived(snap && snap.mem_total > 0 ? snap.mem_used / snap.mem_total : 0);

  /// 事件目标到面板滚动容器之间的内层可滚元素（textarea / 嵌套列表）还能沿该方向滚动时，把 wheel 交还给它。
  function innerCanScroll(root: HTMLElement, target: EventTarget | null, delta: number): boolean {
    let node = target instanceof Element ? target : null;
    while (node && node !== root) {
      if (node instanceof HTMLElement) {
        const style = getComputedStyle(node);
        const scrollable = /(auto|scroll|overlay)/.test(style.overflowY) && node.scrollHeight > node.clientHeight + 1;
        if (scrollable) {
          const atTop = node.scrollTop <= 0;
          const atBottom = node.scrollTop + node.clientHeight >= node.scrollHeight - 1;
          if ((delta > 0 && !atBottom) || (delta < 0 && !atTop)) return true;
        }
      }
      node = node.parentElement;
    }
    return false;
  }

  /// 平滑滚动（scroll.smoothing.*）：仅 enabled 时接管 `.content` 的纵向 wheel；
  /// 减少动效 / 粗指针 / 横向 / 捏合 / 边界 / 内层可滚元素一律不 preventDefault。
  $effect(() => {
    const el = contentEl;
    const config = smoothing;
    if (!el || !config.enabled) return;
    if (typeof window === "undefined" || typeof requestAnimationFrame !== "function") return;
    if (window.matchMedia?.("(prefers-reduced-motion: reduce)").matches) return;
    if (window.matchMedia?.("(pointer: coarse)").matches) return;

    let frame = 0;
    let target = el.scrollTop;
    let from = el.scrollTop;
    let startedAt = 0;
    let lastApplied = el.scrollTop;

    const stop = () => {
      if (frame) cancelAnimationFrame(frame);
      frame = 0;
    };

    const tick = (now: number) => {
      frame = 0;
      /// 键盘 / 滚动条在动画期间改了 scrollTop：放弃动画，把控制权交还用户。
      if (Math.abs(el.scrollTop - lastApplied) > 1) {
        target = el.scrollTop;
        return;
      }
      const { top, done } = smoothScrollFrame({ from, to: target, elapsed: now - startedAt, duration: config.duration });
      const next = clampScrollTop(top, el.scrollHeight, el.clientHeight);
      if (next !== el.scrollTop) el.scrollTop = next;
      lastApplied = el.scrollTop;
      if (done) {
        target = lastApplied;
        return;
      }
      frame = requestAnimationFrame(tick);
    };

    const onWheel = (event: WheelEvent) => {
      const style = getComputedStyle(el);
      if (!/(auto|scroll|overlay)/.test(style.overflowY)) return;
      const delta = wheelScrollDelta(
        {
          deltaX: event.deltaX,
          deltaY: event.deltaY,
          deltaMode: event.deltaMode,
          ctrlKey: event.ctrlKey,
          viewportHeight: el.clientHeight,
          scrollTop: el.scrollTop,
          scrollHeight: el.scrollHeight,
          clientHeight: el.clientHeight,
        },
        config,
      );
      if (delta === null || innerCanScroll(el, event.target, delta)) return;
      event.preventDefault();
      if (!frame) target = el.scrollTop;
      target = clampScrollTop(target + delta, el.scrollHeight, el.clientHeight);
      if (!(config.duration > 0)) {
        stop();
        el.scrollTop = target;
        lastApplied = target;
        return;
      }
      from = el.scrollTop;
      lastApplied = from;
      startedAt = performance.now();
      if (!frame) frame = requestAnimationFrame(tick);
    };

    el.addEventListener("wheel", onWheel, { passive: false });
    return () => {
      el.removeEventListener("wheel", onWheel);
      stop();
    };
  });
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
  <header class="tabs" role="toolbar" tabindex="-1" aria-label="面板页签（空白处可拖动面板）" onmousedown={startPanelDrag}>
    {#each panelTabs as item (item.id)}
      <button
        class="tab"
        class:active={tab === item.id}
        onclick={() => (tab = item.id)}
      >{item.label}</button>
    {/each}
  </header>

  <main class="content" class:flush={tab === "clipboard"} bind:this={contentEl}>
    {#if tab === "system"}
      <SystemPage
        {snap}
        {cpuHistory}
        panel={panelSettings?.systemMonitor.panel}
        sampleInterval={panelSettings?.systemMonitor.sampleInterval}
        initialDetail={queryDetail && DETAILS.includes(queryDetail) ? (queryDetail as any) : null}
      />
    {:else if tab === "network"}
      <NetworkPage
        snap={snap}
        rxHistory={rxHistory}
        txHistory={txHistory}
        processNetEnabled={panelSettings?.systemMonitor.processNet.enabled ?? true}
      />
    {:else if tab === "clipboard"}
      <ClipboardPage />
    {:else if tab === "snip"}
      <SnipPage />
    {:else if tab === "billing"}
      <BillingPage />
    {:else if tab === "token"}
      <TokenPage />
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
