<script lang="ts">
  import { onMount, untrack } from "svelte";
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
  import { HIDDEN_PANEL_TAB_IDS, PANEL_TABS } from "./lib/settings/defaults";
  import { resolvePanelTabs } from "./lib/settings/panelOrder";
  import { clampScrollTop, smoothScrollFrame, wheelScrollDelta } from "./lib/scrollSmoothing";
  import { applyColorScheme, watchSystemScheme } from "./lib/settings/theme";
  import { panelStartDrag } from "./lib/panel";
  import type { Settings, SmoothingSettings } from "./lib/settings/types";
  import PanelIcon from "./lib/PanelIcon.svelte";
  import ShortcutsSheet from "./lib/ShortcutsSheet.svelte";
  import { APP_VERSION } from "./lib/version";

  // 覆盖层窗口用同一个前端包：URL 带 ?overlay= 就只渲染截图覆盖层，不挂面板数据流。
  const overlayParams = parseOverlayParams(location.search);

  // 设置是独立窗口（label settings）：同一份前端包，?window=settings 只渲染设置窗口。
  const windowParams = new URLSearchParams(location.search);
  const isSettingsWindow = windowParams.get("window") === "settings";
  const settingsTab = windowParams.get("tab");

  /// 默认顺序与文案来自 settings/defaults（与 core DEFAULT_PANEL_TABS 同步）；
  /// 实际渲染顺序由 settings.order.panelTabs 经 resolvePanelTabs 决定（遗漏页追加在末尾）。
  const TABS = PANEL_TABS;

  /// 页签栏只显示 PANEL_TABS（网络 / 额度 / Token / 系统）；剪贴板与截图不上栏，
  /// 但托盘菜单与热键仍会以 ?tab=clipboard / ?tab=snip 打开，所以深链校验要把它们算作合法页。
  const TAB_IDS: string[] = [...TABS.map((item) => item.id), ...HIDDEN_PANEL_TAB_IDS];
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
  let segEl = $state<HTMLElement | null>(null);
  let tabSlider = $state<{ left: number; width: number } | null>(null);
  /// 快捷键速查浮层（P0-8）：打开不改动 content 滚动，关闭后还焦点（组件内处理）。
  let shortcutsOpen = $state(false);
  /// 面板设置读取失败（首次 / settings:changed / 重试）：保留上次成功的 panelSettings，底部状态带可重试。
  let settingsFailed = $state(false);
  let settingsRetrying = $state(false);
  let disposed = false;

  const DEFAULT_SMOOTHING: SmoothingSettings = { enabled: false, speedGain: 1, duration: 300, minStep: 0.5, reverse: false };
  const panelTabs = $derived(resolvePanelTabs(panelSettings?.settings.order.panelTabs, TABS));
  const activeTabIndex = $derived(panelTabs.findIndex((item) => item.id === tab));
  /// roving tabindex：active 不在可见页签（深链 clipboard/snip）时把 0 让给第一枚，保证键盘仍能进入页签栏。
  const rovingTabId = $derived(panelTabs[activeTabIndex >= 0 ? activeTabIndex : 0]?.id ?? "");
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

  /// 主面板设置读取：失败时保留上次成功的值并置失败标记（不静默），由底部状态带提供重试。
  async function loadPanelSettings(origin: string): Promise<void> {
    try {
      const next = await settingsGet();
      if (disposed) return;
      panelSettings = next;
      settingsFailed = false;
    } catch (error) {
      if (!disposed) settingsFailed = true;
      console.error("[panel] " + origin + "失败，保留上次成功的设置", error);
    }
  }

  async function retrySettings(): Promise<void> {
    if (settingsRetrying) return;
    settingsRetrying = true;
    try {
      const next = await settingsGet();
      if (disposed) return;
      panelSettings = next;
      settingsFailed = false;
    } catch (error) {
      if (!disposed) settingsFailed = true;
      console.error("[panel] 重试读取设置失败，保留上次成功的设置", error);
    } finally {
      settingsRetrying = false;
    }
  }

  function isEditableTarget(target: EventTarget | null): boolean {
    if (!(target instanceof HTMLElement)) return false;
    if (target.isContentEditable) return true;
    const tag = target.tagName;
    if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return true;
    return !!target.closest('[contenteditable]:not([contenteditable="false"])');
  }

  /// ? 打开速查：仅面板模式、焦点不在输入类元素、浮层未开、无 ⌘/Ctrl/Alt 修饰（Shift 用来打 ?）。
  function onPanelKeydown(event: KeyboardEvent): void {
    if (overlayParams || isSettingsWindow) return;
    if (event.defaultPrevented) return;
    if (event.metaKey || event.ctrlKey || event.altKey) return;
    if (event.key !== "?" || shortcutsOpen || isEditableTarget(event.target)) return;
    event.preventDefault();
    shortcutsOpen = true;
  }

  onMount(() => {
    if (overlayParams || isSettingsWindow) return;
    const stopTheme = watchSystemScheme(() => {
      if (panelSettings) applyColorScheme(panelSettings.appearance.theme);
    });
    void loadPanelSettings("首次读取设置");
    let offSettings: (() => void) | undefined;
    if (!isMockMode) {
      listen("settings:changed", () => {
        void loadPanelSettings("设置变更后重读设置");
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

  /// 页签滑块贴合当前 active tab（offsetLeft/offsetWidth 相对 .seg）；active 不在可见页签时隐藏。
  function measureTabSlider(): void {
    const active = segEl?.querySelector<HTMLElement>(".tab.active");
    if (!active) {
      tabSlider = null;
      return;
    }
    const next = { left: active.offsetLeft, width: active.offsetWidth };
    const current = untrack(() => tabSlider);
    if (!current || current.left !== next.left || current.width !== next.width) tabSlider = next;
  }

  /// 页签数/顺序可变 + 窗口缩放：ResizeObserver 盯 .seg 尺寸，tab 或 panelTabs 变化时同步量一次。
  $effect(() => {
    void tab;
    void panelTabs;
    const seg = segEl;
    if (!seg) return;
    measureTabSlider();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(() => measureTabSlider());
    observer.observe(seg);
    return () => observer.disconnect();
  });

  function activateTab(index: number): void {
    const next = panelTabs[index];
    if (!next) return;
    tab = next.id;
    segEl?.querySelectorAll<HTMLButtonElement>(".tab")[index]?.focus();
  }

  /// WAI-ARIA tabs：←/→ 循环，Home/End 首尾，自动激活并把焦点带到新页签。
  function onTabKeydown(event: KeyboardEvent): void {
    if (event.altKey || event.ctrlKey || event.metaKey) return;
    if (!(event.target instanceof Element && event.target.closest('[role="tab"]'))) return;
    const count = panelTabs.length;
    if (count === 0) return;
    let next: number;
    if (event.key === "ArrowRight") next = activeTabIndex < 0 ? 0 : (activeTabIndex + 1) % count;
    else if (event.key === "ArrowLeft") next = activeTabIndex < 0 ? count - 1 : (activeTabIndex - 1 + count) % count;
    else if (event.key === "Home") next = 0;
    else if (event.key === "End") next = count - 1;
    else return;
    event.preventDefault();
    activateTab(next);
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

<svelte:window onkeydown={onPanelKeydown} />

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
    <div class="seg" role="tablist" aria-label="面板页签（空白处可拖动面板）" tabindex="-1" bind:this={segEl} onkeydown={onTabKeydown}>
      {#if tabSlider}
        <span class="tab-slider" aria-hidden="true" style={`transform: translateX(${tabSlider.left}px); width: ${tabSlider.width}px;`}></span>
      {/if}
      {#each panelTabs as item (item.id)}
        <button
          id={`tab-${item.id}`}
          class="tab"
          role="tab"
          aria-selected={tab === item.id}
          aria-controls="panel-content"
          tabindex={rovingTabId === item.id ? 0 : -1}
          class:active={tab === item.id}
          onclick={() => (tab = item.id)}
        ><PanelIcon id={item.id} size={13} /><span>{item.label}</span></button>
      {/each}
    </div>
  </header>

  <div id="panel-content" class="content" class:flush={tab === "clipboard"} role="tabpanel" aria-labelledby={activeTabIndex >= 0 ? `tab-${tab}` : undefined} bind:this={contentEl}>
    {#key tab}
    <div class="pane">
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
    </div>
    {/key}
  </div>

  <footer class="band">
    <span class="stat">
      <span>CPU {snap ? formatPercent(snap.cpu) : "—"}</span>
      <span class="meter" aria-hidden="true"><i style={`width:${snap ? Math.min(100, Math.max(0, snap.cpu)) : 0}%`}></i></span>
    </span>
    <span class="stat">
      <span>内存 {snap ? formatPercent(memRatio) : "—"}</span>
      <span class="meter" aria-hidden="true"><i style={`width:${memRatio > 0 ? Math.min(100, Math.max(0, memRatio * 100)) : 0}%`}></i></span>
    </span>
    <span class="spring"></span>
    {#if settingsFailed}
      <button
        type="button"
        class="band-error"
        data-testid="settings-retry"
        disabled={settingsRetrying}
        title="重新读取面板设置"
        onclick={() => void retrySettings()}
      >{settingsRetrying ? "重试中…" : "设置读取失败 · 重试"}</button>
    {/if}
    <span class="muted">v{APP_VERSION} · 采样中</span>
    <button
      type="button"
      class="band-shortcuts"
      aria-label="快捷键速查"
      aria-haspopup="dialog"
      aria-expanded={shortcutsOpen}
      title="快捷键速查（?）"
      data-testid="shortcuts-open"
      onclick={() => (shortcutsOpen = true)}
    >?</button>
  </footer>
  {#if shortcutsOpen}
    <ShortcutsSheet settings={panelSettings} onclose={() => (shortcutsOpen = false)} />
  {/if}
</div>
{/if}

<style>
  /* 面板：原生 Popover 毛玻璃（NSVisualEffectView）之上只叠一层薄 veil；
     圆角、描边与阴影由这里自绘（窗口无边框）。不叠 backdrop-filter，模糊交给系统合成。 */
  .panel {
    height: 100vh;
    display: flex;
    flex-direction: column;
    position: relative;
    /* 液态玻璃：顶部一层 specular 高光 + 更薄的 veil（--panel-veil 在 app.css 的面板作用域覆盖）；
       原生 NSVisualEffectView / NSGlassEffectView 的材质从下面透出来，不叠 backdrop-filter。 */
    background:
      linear-gradient(180deg, color-mix(in srgb, var(--glass-specular) 40%, transparent) 0%, transparent 54px),
      var(--window-veil);
    border-radius: var(--r-window);
    overflow: hidden;
    box-shadow:
      inset 0 1px 0 var(--glass-rim),
      inset 0 0 0 0.5px var(--window-bevel),
      inset 0 1px 16px color-mix(in srgb, var(--glass-rim-inner) 50%, transparent),
      0 0 0 0.5px var(--window-edge),
      var(--shadow-window);
  }

  /* 顶边玻璃高光线：中间亮、两端收，模拟液态玻璃的折射边缘。 */
  .panel::before {
    content: "";
    position: absolute;
    inset: 0 0 auto 0;
    height: 1px;
    background: linear-gradient(90deg, transparent 2%, var(--glass-rim) 28%, var(--glass-rim) 72%, transparent 98%);
    pointer-events: none;
    z-index: 3;
  }

  /* 顶部 chrome：macOS 分段控件（segmented control），整条可拖动面板。 */
  .tabs {
    flex: 0 0 auto;
    display: flex;
    align-items: center;
    height: 36px;
    padding: 4px 8px 3px;
    background: linear-gradient(180deg, color-mix(in srgb, var(--glass-rim-inner) 55%, transparent), transparent);
  }

  .seg {
    flex: 1 1 auto;
    display: flex;
    align-items: center;
    gap: 2px;
    height: 28px;
    padding: 2px;
    position: relative;
    border-radius: 8px;
    background: var(--fill);
    box-shadow: inset 0 0.5px 0 color-mix(in srgb, var(--ink) 7%, transparent);
  }

  /* 选中滑块：translateX + 宽度贴合当前 active tab，180ms 跟随；页签数/窗口宽度变化由 JS 重量。 */
  .tab-slider {
    position: absolute;
    top: 2px;
    left: 0;
    height: 24px;
    border-radius: 7px;
    background: var(--seg-active);
    box-shadow:
      var(--control-highlight),
      0 0.5px 2px rgba(0, 0, 0, 0.16),
      0 0 0 0.5px color-mix(in srgb, var(--ink) 8%, transparent);
    pointer-events: none;
    z-index: 0;
    transition: transform var(--dur) var(--ease), width var(--dur) var(--ease);
  }

  .tab {
    position: relative;
    z-index: 1;
    appearance: none;
    flex: 1 1 0;
    min-width: 0;
    height: 24px;
    border: 0;
    padding: 0 4px;
    border-radius: 7px;
    background: transparent;
    color: var(--ink-2);
    font: inherit;
    font-size: 11.5px;
    font-weight: 500;
    line-height: 1;
    letter-spacing: 0.005em;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 3px;
    white-space: nowrap;
    cursor: default;
    transition: background var(--dur-fast) var(--ease), color var(--dur-fast) var(--ease);
  }

  .tab :global(.ic) { opacity: 0.72; transition: color var(--dur-fast) var(--ease); }
  .tab:hover { color: var(--ink); }
  .tab:hover :global(.ic) { opacity: 0.9; }

  .tab.active {
    color: var(--ink);
    font-weight: 600;
  }
  .tab.active :global(.ic) { opacity: 1; color: var(--accent); }

  .content {
    flex: 1 1 auto;
    overflow-y: auto;
    padding: 4px 10px 8px;
    scrollbar-width: none;
  }

  .content::-webkit-scrollbar { width: 0; }

  /* 切页内容：140ms 淡入上移 3px；{#key tab} 重建页组件时重播。高度撑满，保留各页 height:100% 的语义。 */
  .pane {
    height: 100%;
    animation: yilan-pane-in var(--dur-quick) var(--ease);
  }

  /* 剪贴板页自己管滚动与底部 102pt 详情区，不能套外层 padding / 滚动。 */
  .content.flush {
    padding: 0;
    overflow: hidden;
  }

  .muted { color: var(--ink-3); font-size: 11px; }

  /* 底部状态带（24px）：透出材质；CPU/内存附 micro meter（设计规格 r1）。深浅色都走 token。 */
  .band {
    flex: 0 0 auto;
    height: 24px;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 0 10px;
    border-top: 0.5px solid var(--hairline);
    background: var(--chrome);
    font-size: 11px;
    font-variant-numeric: tabular-nums;
    color: var(--ink-3);
  }

  .stat { display: inline-flex; align-items: center; gap: 6px; white-space: nowrap; }
  .muted { flex: 0 1 auto; min-width: 0; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }

  /* 底栏速查入口：18px 小按钮，11px 字号，不挤破 432 宽布局。 */
  .band-shortcuts {
    appearance: none;
    flex: 0 0 auto;
    width: 18px;
    height: 18px;
    padding: 0;
    border: 1px solid var(--hairline);
    border-radius: 5px;
    background: var(--control);
    color: var(--ink-2);
    font: inherit;
    font-size: 11px;
    font-weight: 600;
    line-height: 1;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
  }
  .band-shortcuts:hover { color: var(--ink); border-color: var(--hairline-strong); }
  .band-shortcuts:focus-visible { outline: 2px solid color-mix(in srgb, var(--accent) 62%, transparent); outline-offset: 1px; }
  .band-error {
    appearance: none;
    flex: 0 0 auto;
    height: 18px;
    padding: 0 6px;
    border: 1px solid color-mix(in srgb, var(--danger) 40%, transparent);
    border-radius: 5px;
    background: var(--danger-tint);
    color: var(--danger);
    font: inherit;
    font-size: 11px;
    line-height: 1;
    white-space: nowrap;
    cursor: pointer;
  }
  .band-error:hover:not(:disabled) { border-color: var(--danger); }
  .band-error:disabled { opacity: 0.6; cursor: default; }
  .band-error:focus-visible { outline: 2px solid color-mix(in srgb, var(--accent) 62%, transparent); outline-offset: 1px; }
  .meter {
    display: inline-block;
    width: 28px;
    height: 3px;
    border-radius: 2px;
    background: var(--track);
    overflow: hidden;
  }
  .meter i { display: block; height: 100%; border-radius: 2px; background: var(--accent); }
  .stat:nth-child(2) .meter i { background: var(--success-fill); }
  .spring { flex: 1 1 auto; }
</style>
