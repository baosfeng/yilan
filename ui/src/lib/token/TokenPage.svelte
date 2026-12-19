<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import type {
    TokenDetail,
    TokenDetailKind,
    TokenDimension,
    TokenRange,
    TokenSnapshot,
    TokenStatus,
  } from "./types";
  import { RANGE_LABEL, sourceLabel, usageTotal } from "./types";
  import * as api from "./api";
  import { isMockMode } from "../mock";
  import { formatRelativeTime } from "../format";
  import { formatCount, formatClock } from "./format";
  import { tokenSettingsGet, tokenSettingsPatch } from "../settings/token_api";
  import { normalizeSourceFilter, resolveSourceFilter } from "./sourceFilter";
  import Segmented from "./Segmented.svelte";
  import OverviewScreen from "./OverviewScreen.svelte";
  import DistroScreen from "./DistroScreen.svelte";
  import DetailFrame from "./detail/DetailFrame.svelte";
  import CacheDetail from "./detail/CacheDetail.svelte";
  import BucketDetail from "./detail/BucketDetail.svelte";
  import HourlyDetail from "./detail/HourlyDetail.svelte";
  import TrendDetail from "./detail/TrendDetail.svelte";

  /// 页头 + 屏切换 + 屏内容 + 屏页脚；内容预算 385pt（=CSS px），二级页覆盖同一舞台、面板不跳高。
  const RANGES = [
    { id: "today", label: "今日" },
    { id: "days7", label: "近 7 天" },
    { id: "days30", label: "近 30 天" },
  ];
  const SCREENS = [
    { id: "overview", label: "总览" },
    { id: "distro", label: "分布" },
  ];

  // 开发/截图直达：?screen=distro / ?range=days7 / ?detail=cache
  const initialParams = new URLSearchParams(location.search);
  const initialRangeRaw = initialParams.get("range");
  const initialRange: TokenRange =
    initialRangeRaw === "days7" || initialRangeRaw === "days30" ? initialRangeRaw : "today";
  let range = $state<TokenRange>(initialRange);
  const initialScreen = initialParams.get("screen");
  let screen = $state<"overview" | "distro">(initialScreen === "distro" ? "distro" : "overview");
  /// 来源筛选：all / dsh / claude-code / codex / opencode / gemini / copilot / openclaw。
  /// ?source= 直达优先（非法也回 all）；无参数时加载 settings.token.selectedSource。
  const initialSourceParam = initialParams.get("source");
  let source = $state<string>(resolveSourceFilter(initialSourceParam, null));
  const initialDetailRaw = initialParams.get("detail");
  const initialDetail: TokenDetailKind | null =
    initialDetailRaw === "cache" || initialDetailRaw === "bucket" || initialDetailRaw === "hourly" || initialDetailRaw === "trend"
      ? initialDetailRaw
      : null;
  let dimension = $state<TokenDimension>("project");
  let snapshot = $state<TokenSnapshot | null>(null);
  let status = $state<TokenStatus | null>(null);
  let loading = $state(true);
  let failure = $state<string | null>(null);
  let statusFailure = $state<string | null>(null);
  let settingsWarning = $state<string | null>(null);
  let refreshing = $state(false);
  let detailKind = $state<TokenDetailKind | null>(null);
  let detail = $state<TokenDetail | null>(null);
  let detailLoading = $state(false);
  let detailError = $state<string | null>(null);
  let detailBucket = $state(0);
  let stageEl: HTMLDivElement | undefined = $state();

  let loadSeq = 0;

  function errorText(error: unknown): string {
    return error instanceof Error ? error.message : String(error);
  }

  async function load(
    nextRange: TokenRange = range,
    nextDimension: TokenDimension = dimension,
    nextSource: string = source,
  ): Promise<void> {
    const seq = ++loadSeq;
    loading = true;
    failure = null;
    try {
      const snap = await api.tokenSnapshot(nextRange, nextDimension, nextSource);
      if (seq !== loadSeq) return;
      snapshot = snap;
      failure = null;
    } catch (error) {
      if (seq !== loadSeq) return;
      snapshot = null;
      failure = errorText(error);
    }
    if (seq === loadSeq) loading = false;
  }

  async function loadStatus(): Promise<void> {
    try {
      status = await api.tokenStatus();
      statusFailure = null;
    } catch (error) {
      status = null;
      statusFailure = errorText(error);
    }
  }

  async function refresh(): Promise<void> {
    if (refreshing) return;
    refreshing = true;
    try {
      status = await api.tokenRefresh();
      statusFailure = null;
    } catch (error) {
      /* 状态拿不到不阻断快照刷新，但显式提示在页脚 */
      statusFailure = errorText(error);
    }
    await load();
    refreshing = false;
  }

  async function openDetail(kind: TokenDetailKind, bucket = 0): Promise<void> {
    detailKind = kind;
    detailBucket = bucket;
    detail = null;
    detailError = null;
    detailLoading = true;
    stageEl?.scrollTo({ top: 0 });
    try {
      detail = await api.tokenDetail(kind, range, bucket, source);
      detailError = null;
    } catch (error) {
      detail = null;
      detailError = errorText(error);
    }
    detailLoading = false;
  }

  function retryDetail(): void {
    if (detailKind) void openDetail(detailKind, detailBucket);
  }

  function closeDetail(): void {
    detailKind = null;
    detail = null;
    detailError = null;
    detailLoading = false;
  }

  function setRange(id: string): void {
    const next = id as TokenRange;
    if (next === range) return;
    range = next;
    closeDetail();
    void load();
  }

  function setScreen(id: string): void {
    const next = id as "overview" | "distro";
    if (next === screen) return;
    screen = next;
    stageEl?.scrollTo({ top: 0 });
  }

  function setDimension(id: string): void {
    const next = id as TokenDimension;
    if (next === dimension) return;
    dimension = next;
    void load(range, next);
  }

  function setSource(id: string): void {
    const next = normalizeSourceFilter(id);
    if (next === source) return;
    source = next;
    closeDetail();
    void load(range, dimension, next);
    void persistSource(next);
  }

  /// 选中来源写回 settings.token.selectedSource；真实环境失败只告警，不阻塞界面。
  async function persistSource(next: string): Promise<void> {
    try {
      await tokenSettingsPatch({ token: { selectedSource: next } });
      settingsWarning = null;
    } catch (error) {
      console.warn("保存 Token 来源筛选失败", error);
      settingsWarning = `来源筛选保存失败：${errorText(error)}`;
    }
  }

  /// 没有 ?source= 直达参数时，用持久化的 settings.token.selectedSource 作为初始筛选。
  async function initSourceFromSettings(): Promise<void> {
    if (initialSourceParam !== null) return;
    try {
      const settings = await tokenSettingsGet();
      settingsWarning = null;
      const persisted = normalizeSourceFilter(settings.token?.selectedSource);
      if (persisted !== source) {
        source = persisted;
        closeDetail();
      }
    } catch (error) {
      console.warn("读取 Token 来源筛选设置失败", error);
      settingsWarning = `读取来源筛选设置失败：${errorText(error)}`;
    }
  }

  /// Esc：二级页返回；主屏再按 Esc 收起面板（DEV 浏览器退化为失焦）。
  async function closePanel(): Promise<void> {
    if (isMockMode) {
      (document.activeElement as HTMLElement | null)?.blur();
      return;
    }
    const { getCurrentWindow } = await import("@tauri-apps/api/window");
    await getCurrentWindow().hide();
  }

  function onKeydown(event: KeyboardEvent): void {
    if (event.key !== "Escape") return;
    event.preventDefault();
    if (detailKind) closeDetail();
    else void closePanel();
  }

  onMount(() => {
    void (async () => {
      await initSourceFromSettings();
      await load();
      if (initialDetail) void openDetail(initialDetail, 0);
    })();
    void loadStatus();
    if (isMockMode) return;
    let disposed = false;
    let stop: (() => void) | undefined;
    listen<TokenStatus>("yilan://token-updated", (event) => {
      status = event.payload;
      void load();
      // 二级页与主面板取同一份事件快照：索引推进后必须一起刷新，
      // 否则会出现「主面板 98.7% / 二级页全 0」这种自相矛盾的画面。
      if (detailKind) void openDetail(detailKind, detailBucket);
    })
      .then((unlisten) => (disposed ? unlisten() : (stop = unlisten)))
      .catch((reason) => console.warn("订阅 Token 更新失败：", reason));
    return () => {
      disposed = true;
      stop?.();
    };
  });

  const sessions = $derived(snapshot ? snapshot.summary.sessions : null);
  const rangeLabel = $derived(RANGE_LABEL[range]);
  const detailTitle = $derived(
    detailKind === "cache"
      ? "缓存命中"
      : detailKind === "bucket"
        ? "单桶详情"
        : detailKind === "hourly"
          ? "按小时三段"
          : detailKind === "trend"
            ? "天趋势明细"
            : "",
  );

  /// 来源切换条：全部 + 窗口内有数据 / 当前选中的来源（数字只用于 title，条不撑高）。
  const sourceChips = $derived.by(() => {
    const rows = snapshot?.sources ?? [];
    const chips = [
      { id: "all", label: "全部", title: "全部来源" },
      ...rows.map((row) => ({
        id: row.source,
        label: row.label,
        title: `${row.label} · ${formatCount(usageTotal(row.totals.usage))} tok · ${formatCount(row.totals.requests)} 请求 · ${formatCount(row.sessions)} 会话${row.unpriced_requests > 0 ? ` · 未定价 ${formatCount(row.unpriced_requests)} 请求` : ""}`,
      })),
    ];
    if (source !== "all" && !chips.some((chip) => chip.id === source)) {
      chips.push({ id: source, label: sourceLabel(source), title: sourceLabel(source) });
    }
    return chips;
  });

  const statusText = $derived.by(() => {
    if (statusFailure) return `数据源状态不可用 · ${statusFailure}`;
    if (!status) return "数据源状态不可用 · —";
    if (!status.available) return `数据源不可用 · ${status.error ?? "未知原因"}`;
    if (status.indexing) return `索引中 · ${formatCount(status.indexed_files)} / ${formatCount(status.total_files)} 文件`;
    const scan = status.last_scan_ms ? formatRelativeTime(status.last_scan_ms / 1000) : "—";
    return `已索引 ${formatCount(status.indexed_files)} / ${formatCount(status.total_files)} 文件 · ${formatCount(status.event_count)} 事件 · 上次扫描 ${scan}`;
  });

  const generated = $derived(snapshot ? `生成于 ${formatClock(snapshot.generated_ms)}` : "—");
</script>

<svelte:window onkeydown={onKeydown} />

<div class="page" data-testid="token-page" data-source={source}>
  <header class="head">
    <h1>Token</h1>
    <span
      class="source"
      title="数据源：DSH · Claude Code · Codex · OpenCode（本机会话事件流）"
      data-testid="token-source-badge"
    >{source === "all" ? "全部来源" : sourceLabel(source)}</span>
    <span class="sessions">{sessions == null ? "— 会话" : `${formatCount(sessions)} 会话`}</span>
    <div class="head-actions">
      <Segmented options={RANGES} value={range} onchange={setRange} ariaLabel="统计范围" />
      <button
        type="button"
        class="refresh"
        class:spinning={refreshing}
        aria-label="刷新 Token 索引"
        title="刷新索引（增量）"
        onclick={refresh}
        data-testid="token-refresh"
      >
        <svg viewBox="0 0 16 16" aria-hidden="true">
          <path d="M13 8a5 5 0 1 1-1.6-3.7M13 2.6V6h-3.4" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" />
        </svg>
      </button>
    </div>
  </header>

  <div class="stage" bind:this={stageEl} class:detail={!!detailKind}>
    {#if detailKind}
      {#if detail}
        <DetailFrame
          title={detailTitle}
          subtitle={`${rangeLabel} · ${detailKind === "bucket" ? "点击的柱" : "当前范围"}`}
          onBack={closeDetail}
        >
          {#if detail.kind === "cache"}
            <CacheDetail {detail} />
          {:else if detail.kind === "bucket"}
            <BucketDetail {detail} />
          {:else if detail.kind === "hourly"}
            <HourlyDetail {detail} />
          {:else}
            <TrendDetail {detail} />
          {/if}
        </DetailFrame>
      {:else}
        {#if detailError}
          <div class="failed">
            <p class="failed-title">明细读取失败</p>
            <p class="failed-sub">{detailError}</p>
            <button type="button" onclick={retryDetail}>重试</button>
          </div>
        {:else}
          <div class="stage-hint">{detailLoading ? "加载明细…" : "明细不可用 · —"}</div>
        {/if}
      {/if}
    {:else}
      <div class="switch">
        <Segmented options={SCREENS} value={screen} onchange={setScreen} ariaLabel="切换 Token 屏：总览 / 分布" />
        <div class="source-bar" role="group" aria-label="按来源筛选：全部 / DSH / Claude Code / Codex / OpenCode">
          {#each sourceChips as chip (chip.id)}
            <button
              type="button"
              class="source-chip"
              class:active={source === chip.id}
              aria-pressed={source === chip.id}
              title={chip.title}
              data-testid={`token-source-${chip.id}`}
              onclick={() => setSource(chip.id)}
            >{chip.label}</button>
          {/each}
        </div>
      </div>
      <div class="screen">
        {#if snapshot}
          {#if screen === "overview"}
            <OverviewScreen
              {snapshot}
              onOpenCache={() => openDetail("cache")}
              onOpenHourly={() => openDetail("hourly")}
              onOpenTrend={() => openDetail("trend")}
              onOpenBucket={(index) => openDetail("bucket", snapshot?.series[index]?.start_ms ?? 0)}
            />
          {:else}
            <DistroScreen {snapshot} {dimension} onDimension={setDimension} />
          {/if}
        {:else if failure}
          <div class="failed">
            <p class="failed-title">Token 数据不可用</p>
            <p class="failed-sub">{failure}</p>
            <button type="button" onclick={() => load()}>重试</button>
          </div>
        {:else}
          <div class="placeholder">{loading ? "加载 Token 用量…" : "暂无 Token 数据 · —"}</div>
        {/if}
      </div>
    {/if}
  </div>

  <footer class="band" data-testid="token-status">
    <span class="band-left" title={settingsWarning ?? status?.error ?? statusText}>{settingsWarning ?? statusText}</span>
    <span class="band-right">{generated} · Asia/Shanghai</span>
  </footer>
</div>

<style>
  .page {
    height: 100%;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }

  .head {
    flex: 0 0 30px;
    display: flex;
    align-items: center;
    gap: 5px;
    padding: 0 2px;
  }

  h1 {
    margin: 0;
    font-size: 14.5px;
    font-weight: 700;
    letter-spacing: -0.01em;
    line-height: 1.2;
  }

  .source {
    font-size: 11px;
    line-height: 1.4;
    color: var(--accent-ink);
    padding: 1px 5px;
    border-radius: 5px;
    background: var(--accent-tint);
    white-space: nowrap;
  }

  .sessions {
    font-size: 11px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .head-actions {
    margin-left: auto;
    display: flex;
    align-items: center;
    gap: 4px;
  }

  .refresh {
    width: 24px;
    height: 24px;
    padding: 0;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border: 0.5px solid var(--hairline);
    border-radius: 7px;
    background: var(--control);
    color: var(--ink-2);
    box-shadow: var(--control-highlight);
    cursor: pointer;
  }

  .refresh:hover {
    color: var(--ink);
    border-color: var(--hairline-strong);
  }

  .refresh:focus-visible {
    outline: 2px solid color-mix(in srgb, var(--accent) 55%, transparent);
    outline-offset: 1px;
  }

  .refresh svg {
    width: 13px;
    height: 13px;
    display: block;
  }

  .refresh.spinning svg {
    animation: spin 700ms linear infinite;
  }

  @keyframes spin {
    to { transform: rotate(360deg); }
  }

  .stage {
    flex: 1 1 auto;
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin-top: 2px;
    min-height: 0;
  }

  .switch {
    flex: 0 0 auto;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 3px 5px;
    min-width: 0;
  }

  .source-bar {
    flex: 1 1 100%;
    margin-left: 0;
    display: flex;
    align-items: center;
    justify-content: flex-start;
    flex-wrap: wrap;
    gap: 3px;
    min-width: 0;
    overflow: visible;
  }

  .source-bar::-webkit-scrollbar {
    display: none;
  }

  .source-chip {
    appearance: none;
    flex: 0 0 auto;
    height: 22px;
    padding: 0 5px;
    border: 0.5px solid var(--hairline);
    border-radius: 6px;
    background: var(--control);
    color: var(--ink-2);
    font: inherit;
    font-size: 11px;
    letter-spacing: -0.01em;
    line-height: 1;
    white-space: nowrap;
    cursor: pointer;
  }

  .source-chip:hover {
    color: var(--ink);
    border-color: var(--hairline-strong);
  }

  .source-chip.active {
    color: var(--accent-ink);
    border-color: color-mix(in srgb, var(--accent) 42%, var(--hairline));
    background: var(--accent-tint);
    font-weight: 600;
  }

  .source-chip:focus-visible {
    outline: 2px solid color-mix(in srgb, var(--accent) 55%, transparent);
    outline-offset: 1px;
  }

  .screen {
    flex: 1 1 auto;
    min-height: 0;
  }

  .placeholder,
  .stage-hint {
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    font-size: 12px;
    color: var(--ink-3);
  }

  .failed {
    height: 100%;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 6px;
    text-align: center;
  }

  .failed-title { margin: 0; font-size: 13px; font-weight: 600; color: var(--ink); }
  .failed-sub { margin: 0; font-size: 11.5px; line-height: 1.5; color: var(--ink-3); max-width: 380px; }

  .failed button {
    margin-top: 6px;
    font: inherit;
    font-size: 11.5px;
    height: 26px;
    padding: 0 12px;
    border-radius: var(--r-control);
    border: 0.5px solid var(--hairline);
    background: var(--control);
    color: var(--ink-2);
    cursor: pointer;
  }

  .band {
    flex: 0 0 auto;
    min-height: 18px;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 1px 2px;
    font-size: 11px;
    color: var(--ink-3);
  }

  .band-left {
    min-width: 0;
    line-height: 1.25;
    white-space: normal;
    overflow-wrap: anywhere;
    word-break: keep-all;
  }

  .band-right {
    margin-left: auto;
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }
</style>
