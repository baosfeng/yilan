<script lang="ts">
  /// 样式只落一份：直接复用原型壳 CSS + 各域 CSS；这里只补原生窗口 / 失败重试等生产适配。
  /// 放在最前，保证 CSS 产出顺序与原型构建一致（tokens/reset → shell → 各域）。
  import "../../.open-design/redesign/src/shell.css";
  import "./lib/shell.css";
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import type { MetricsSnapshot } from "./lib/types";
  import { formatPercent } from "./lib/format";
  import SystemPage from "./lib/system/SystemPage.svelte";
  import NetworkPage from "./lib/NetworkPage.svelte";
  import ClipboardPage from "./lib/clipboard/ClipboardPage.svelte";
  import ClipboardPopup from "./lib/clipboard/ClipboardPopup.svelte";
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
  import { navigate, route } from "./lib/router.svelte.ts";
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
  // 剪贴板底部弹出条是独立窗口（label clipboard-popup）：?window=clipboard-popup 只渲染弹出条。
  const isClipboardPopupWindow = windowParams.get("window") === "clipboard-popup";

  /// 默认顺序与文案来自 settings/defaults（与 core DEFAULT_PANEL_TABS 同步）；
  /// 实际渲染顺序由 settings.order.panelTabs 经 resolvePanelTabs 决定（遗漏页追加在末尾）。
  const TABS = PANEL_TABS;

  /// 页签栏只显示 PANEL_TABS（网络 / 额度 / Token / 系统）；剪贴板与截图不上栏，
  /// 但托盘菜单与热键仍会以 ?tab=clipboard / ?tab=snip 打开，所以深链校验要把它们算作合法页。
  const TAB_IDS: string[] = [...TABS.map((item) => item.id), ...HIDDEN_PANEL_TAB_IDS];
  const DETAILS = ["cpu", "gpu", "memory", "disk", "pressure", "sensors"];
  /// 页签由路由驱动（docs/46 §2）：未知/缺失 tab 回退网络；隐藏页 clipboard / snip 深链仍是合法页。
  const tab = $derived(TAB_IDS.includes(route.tab) ? route.tab : "network");
  /// 系统详情深链（旧调用方仍走 initialDetail prop；M21 域组件改读 route.detail）。
  const systemDetail = $derived(route.detail && DETAILS.includes(route.detail) ? (route.detail as any) : null);
  let snap = $state<MetricsSnapshot | null>(null);
  /// 面板显示项：系统页按 systemMonitor.panel.* 过滤卡片；改设置后由 settings:changed 刷新。
  let panelSettings = $state<Settings | null>(null);
  let cpuHistory = $state<number[]>([]);
  let rxHistory = $state<number[]>([]);
  let txHistory = $state<number[]>([]);
  let contentEl = $state<HTMLElement | null>(null);
  /// 快捷键速查浮层（P0-8）：打开不改动 content 滚动，关闭后还焦点（组件内处理）。
  /// ?shortcuts=1 直达速查（docs/46 路由映射；global--shortcuts-sheet parity 依赖）。
  const shortcutsFromUrl = typeof location !== "undefined" && new URLSearchParams(location.search).get("shortcuts") === "1";
  let shortcutsOpen = $state(shortcutsFromUrl);
  /// 关闭速查并把 shortcuts 参数从 URL 去掉（保留 tab/detail 与其他参数）。
  function closeShortcuts(): void {
    shortcutsOpen = false;
    if (route.params.shortcuts !== undefined) {
      navigate(route.tab, { detail: route.detail, params: { ...route.params, shortcuts: undefined }, replace: true });
    }
  }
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
    if (overlayParams || isSettingsWindow || isClipboardPopupWindow) return;
    if (event.defaultPrevented) return;
    if (event.metaKey || event.ctrlKey || event.altKey) return;
    if (event.key !== "?" || shortcutsOpen || isEditableTarget(event.target)) return;
    event.preventDefault();
    shortcutsOpen = true;
  }

  onMount(() => {
    if (overlayParams || isSettingsWindow || isClipboardPopupWindow) return;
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

  function activateTab(index: number): void {
    const next = panelTabs[index];
    if (!next) return;
    navigate(next.id);
    document.querySelectorAll<HTMLButtonElement>(".rd-tab")[index]?.focus();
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

{#if isClipboardPopupWindow}
  <ClipboardPopup />
{:else if isSettingsWindow}
  <SettingsWindow initialTab={settingsTab} />
{:else if overlayParams}
  <SnipOverlay
    sessionId={overlayParams.sessionId}
    displayId={overlayParams.displayId}
    scale={overlayParams.scale}
  />
{:else}
<div class="rd-win" role="application" aria-label={`主面板 · ${panelTabs.find((item) => item.id === tab)?.label ?? tab}`}>
  <header class="rd-tabs" role="toolbar" tabindex="-1" aria-label="面板页签（空白处可拖动面板）" onmousedown={startPanelDrag}>
    <div class="rd-seg" role="tablist" aria-label="面板页签（网络 / 额度 / Token / 系统）" tabindex="-1" onkeydown={onTabKeydown}>
      {#each panelTabs as item (item.id)}
        <button
          id={`tab-${item.id}`}
          type="button"
          class="rd-tab"
          role="tab"
          aria-selected={tab === item.id}
          aria-controls="panel-content"
          tabindex={rovingTabId === item.id ? 0 : -1}
          onclick={() => navigate(item.id)}
        ><PanelIcon id={item.id} size={14} /><span>{item.label}</span></button>
      {/each}
    </div>
  </header>

  <!-- 原型即 <main role="tabpanel">（shell.css 的 .rd-content 选择器依赖它），a11y 告警仅因 ARIA 角色落在 main 上。 -->
  <!-- svelte-ignore a11y_no_noninteractive_element_to_interactive_role -->
  <main
    id="panel-content"
    class="rd-content"
    class:flush={tab === "clipboard"}
    role="tabpanel"
    aria-labelledby={activeTabIndex >= 0 ? `tab-${tab}` : undefined}
    bind:this={contentEl}
  >
    {#key tab}
      {#if tab === "system"}
        <SystemPage
          {snap}
          {cpuHistory}
          panel={panelSettings?.systemMonitor.panel}
          sampleInterval={panelSettings?.systemMonitor.sampleInterval}
          initialDetail={systemDetail}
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
    {/key}
  </main>

  <footer class="rd-band" aria-label="面板状态带">
    <span class="rd-stat">
      <span>CPU <b>{snap ? formatPercent(snap.cpu) : "—"}</b></span>
      <span class="rd-meter" aria-hidden="true"><i style={`width:${snap ? Math.min(100, Math.max(0, snap.cpu)) : 0}%`}></i></span>
    </span>
    <span class="rd-stat">
      <span>内存 <b>{snap ? formatPercent(memRatio) : "—"}</b></span>
      <span class="rd-meter" aria-hidden="true"><i style={`width:${memRatio > 0 ? Math.min(100, Math.max(0, memRatio * 100)) : 0}%`}></i></span>
    </span>
    <span class="rd-spring"></span>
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
    <span class="rd-muted">v{APP_VERSION} · 采样中</span>
    <button
      type="button"
      class="rd-q"
      aria-label="快捷键速查"
      aria-haspopup="dialog"
      aria-expanded={shortcutsOpen}
      title="快捷键速查（?）"
      data-testid="shortcuts-open"
      onclick={() => (shortcutsOpen = true)}
    ><span class="rd-q-box">?</span></button>
  </footer>
  {#if shortcutsOpen}
    <ShortcutsSheet settings={panelSettings} onclose={closeShortcuts} />
  {/if}
</div>
{/if}
