<script lang="ts">
  import type { TokenRange, TokenSnapshot } from "./types";
  import { sourceLabel } from "./types";
  import { formatClock, formatCount } from "./format";
  import {
    SPARK_COLOR,
    blockView,
    cacheStripView,
    familyViews,
    heroView,
    sourceChips,
    sourceShare,
    type StatusModel,
  } from "./viewModel";
  import type { TokenNavState } from "./routes";
  import { followToken, tokenHref } from "./links";
  import Sparkline from "./charts/Sparkline.svelte";
  import MainChart from "./MainChart.svelte";

  let {
    snapshot,
    range,
    source,
    loading,
    failure,
    refreshing,
    refreshed,
    status,
    warning,
    onRefresh,
    onRetry,
    onRange,
    onSource,
  }: {
    snapshot: TokenSnapshot | null;
    range: TokenRange;
    source: string;
    loading: boolean;
    failure: string | null;
    refreshing: boolean;
    refreshed: boolean;
    status: StatusModel;
    warning: string | null;
    onRefresh: () => void;
    onRetry: () => void;
    onRange: (range: TokenRange) => void;
    onSource: (source: string) => void;
  } = $props();

  /// 原型锚点（anchors 任务）：只给原型模板里加了 data-od-id 的来源 chip / 指标卡。
  const CHIP_ANCHORS: Record<string, string> = {
    all: "tk-chip-all",
    dsh: "tk-chip-dsh",
    "claude-code": "tk-chip-claude",
    codex: "tk-chip-codex",
  };
  const FAMILY_ANCHORS: Record<string, string> = {
    uncached: "tk-fam-uncached",
    output: "tk-fam-output",
    cache: "tk-fam-cache",
    requests: "tk-fam-requests",
  };

  const RANGES: { id: TokenRange; label: string }[] = [
    { id: "today", label: "今日" },
    { id: "days7", label: "近 7 天" },
    { id: "days30", label: "近 30 天" },
  ];

  const currency = $derived(snapshot?.cost_currency || "USD");
  const hero = $derived(heroView(snapshot, range, currency));
  const families = $derived(familyViews(snapshot));
  const cache = $derived(cacheStripView(snapshot, currency));
  const block = $derived(blockView(snapshot?.blocks, currency));
  const chips = $derived(sourceChips(snapshot, source, true));
  const badgeLabel = $derived(
    source === "all" ? "全部来源" : (snapshot?.sources?.find((row) => row.source === source)?.label ?? sourceLabel(source)),
  );
  const sessions = $derived(snapshot ? `${formatCount(snapshot.summary.sessions)} 会话` : "— 会话");
  const share = $derived(sourceShare(snapshot, source));
  const badgeTitle = $derived(
    source === "all"
      ? "数据源：DSH · Claude Code · Codex · OpenCode · Gemini CLI · GitHub Copilot CLI · OpenClaw（本机会话事件流）"
      : `当前来源：${badgeLabel}（占 ${share == null ? "—" : `${Math.round(share * 100)}%`}）· 点击下方来源可切换`,
  );
  const leftText = $derived(warning ?? (refreshed ? status.refreshedShort : status.short));
  const leftTitle = $derived(warning ?? status.full);
  const rightText = $derived(`生成于 ${snapshot ? formatClock(snapshot.generated_ms) : "—"} · Asia/Shanghai`);
  const hourlyState: TokenNavState = $derived({ view: "hourly", range, source });
  const trendState: TokenNavState = $derived({ view: "trend", range, source });
  const cacheState: TokenNavState = $derived({ view: "cache", range, source });
  const distroState: TokenNavState = $derived({ view: "distro", range, source });
</script>

<div class="rd rd-panel" data-view="panel/token" data-testid="token-page" data-od-id="tk-root">
  <div class="ph-tk-page" data-od-id="tk-page">
    <header class="ph-head" data-od-id="tk-head">
      <h1 class="ph-h1" data-od-id="tk-title">Token</h1>
      <span class="ph-tk-source" data-src-badge data-od-id="tk-source" title={badgeTitle}>{badgeLabel}</span>
      <span class="ph-tk-sessions" data-sessions data-od-id="tk-sessions">{sessions}</span>
      <span class="ph-tk-head-act">
        <div class="ph-seg" role="group" aria-label="统计范围" data-range-seg data-od-id="tk-range">
          {#each RANGES as item (item.id)}
            <button type="button" aria-pressed={range === item.id} data-range={item.id} onclick={() => onRange(item.id)}>{item.label}</button>
          {/each}
        </div>
        <button
          type="button"
          class="ph-btn icon"
          class:spinning={refreshing}
          aria-label="刷新 Token 索引"
          title="刷新索引（增量）"
          data-refresh
          data-od-id="tk-refresh"
          data-testid="token-refresh"
          aria-busy={refreshing}
          onclick={onRefresh}
        ><svg class="ic" viewBox="0 0 16 16" aria-hidden="true"><path d="M13 8a5 5 0 1 1-1.6-3.7M13 2.6V6h-3.4"/></svg></button>
      </span>
    </header>

    <div class="ph-tk-switch" data-od-id="tk-switch">
      <div class="ph-tk-switch-row">
        <div class="ph-seg" role="tablist" aria-label="切换 Token 屏：总览 / 分布" data-screen-seg data-od-id="tk-screen-seg">
          <button type="button" role="tab" class="on" aria-selected="true" aria-current="page" data-screen="overview" data-od-id="tk-screen-overview">总览</button>
          <a
            href={tokenHref(distroState)}
            data-od-id="tk-screen-distro"
            role="tab"
            aria-selected="false"
            data-screen="distro"
            data-nav="distro"
            data-rd-keep-theme
            title="打开完整分布屏"
            onclick={(event) => followToken(event, distroState)}
          >分布</a>
        </div>
        <span class="ph-muted" data-screen-hint>总览 · 用量 / 缓存 / 5h 窗口</span>
      </div>
      <div
        class="ph-tk-srcbar"
        role="group"
        aria-label="按来源筛选：全部 / DSH / Claude Code / Codex / OpenCode / Gemini CLI / GitHub Copilot CLI / OpenClaw"
        data-srcbar
        data-od-id="tk-srcbar"
      >
        {#each chips as chip (chip.id)}
          <button
            type="button"
            class="ph-tk-srcchip"
            class:active={source === chip.id}
            aria-pressed={source === chip.id}
            data-src={chip.id}
            data-od-id={CHIP_ANCHORS[chip.id]}
            data-testid={`token-source-${chip.id}`}
            title={chip.title}
            onclick={() => onSource(chip.id)}
          >{chip.label}</button>
        {/each}
      </div>
    </div>

    {#if snapshot}
      <div class="ph-tk-overview" data-testid="token-overview">
        <a
          class="ph-card ph-tk-hero ph-tk-click"
          data-od-id="tk-hero"
          href={tokenHref(trendState)}
          onclick={(event) => followToken(event, trendState)}
          data-nav="trend"
          data-rd-keep-theme
          title="总 Token · 查看趋势明细"
        >
          <div class="ph-tk-hero-main">
            <span class="ph-tk-hero-label" data-hero-label>{hero.label}</span>
            <span class="ph-tk-hero-value" data-od-id="tk-hero-value"><span data-hero>{hero.value}</span>{#if hero.showUnit}<em>tok</em>{/if}</span>
          </div>
          <div class="ph-tk-hero-side">
            <span class="ph-tk-delta" class:up={hero.deltaTone === "up"} class:down={hero.deltaTone === "down"} data-delta data-od-id="tk-hero-delta">{hero.deltaText}</span>
            <span class="ph-tk-sub" data-sub>{hero.sub}</span>
          </div>
          <svg class="ph-tk-chev" viewBox="0 0 16 16" aria-hidden="true"><path d="m6.5 4 4 4-4 4" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/></svg>
        </a>
        <div class="ph-tk-families">
          {#each families as family (family.key)}
            {@const target = family.key === "requests" ? trendState : cacheState}
            <a
              class="ph-card ph-tk-fam ph-tk-click"
              data-od-id={FAMILY_ANCHORS[family.key]}
              href={tokenHref(target)}
              onclick={(event) => followToken(event, target)}
              data-nav={family.key === "requests" ? "trend" : "cache"}
              data-rd-keep-theme
              title={`${family.label} · ${family.key === "requests" ? "查看趋势明细" : "查看缓存命中详情"}`}
            >
              <div class="ph-tk-fam-text">
                <span class="ph-tk-fam-label">{family.label}<svg class="ph-tk-chev sm" viewBox="0 0 16 16" aria-hidden="true"><path d="m6.5 4 4 4-4 4" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"/></svg></span>
                <span class="ph-tk-fam-line"><span class="ph-tk-fam-value" data-fam={family.key}>{family.value}</span><span class="ph-tk-fam-share" data-share={family.key}>{family.share}</span></span>
              </div>
              <Sparkline values={family.spark} color={SPARK_COLOR[family.key]} kind={family.key} />
            </a>
          {/each}
        </div>
        <a
          class="ph-card ph-tk-cache ph-tk-click"
          data-od-id="tk-cache"
          data-cache-strip
          data-testid="cache-strip"
          href={tokenHref(cacheState)}
          onclick={(event) => followToken(event, cacheState)}
          data-nav="cache"
          data-rd-keep-theme
          title="查看缓存命中详情"
        >
          <svg class="ring" viewBox="0 0 30 30" aria-hidden="true"><circle cx="15" cy="15" r="12.4" fill="none" stroke="var(--track)" stroke-width="3.2"/><circle cx="15" cy="15" r="12.4" fill="none" stroke="var(--accent)" stroke-width="3.2" stroke-linecap="round" stroke-dasharray={cache.ringDash} stroke-dashoffset={cache.ringOffset} transform="rotate(-90 15 15)" data-ring/></svg>
          <span class="ph-tk-cache-rate" data-hit data-od-id="tk-cache-rate">{cache.rate}</span>
          <span class="ph-tk-cache-label">命中率</span>
          <span class="ph-tk-cache-parts" data-cache-parts title={cache.title}>缓存 <b data-cache-read>{cache.read}</b> · 未缓存 <b data-cache-uncached>{cache.uncached}</b> · 省 <b data-cache-saved>{cache.saved}</b></span>
          <svg class="ph-tk-chev" viewBox="0 0 16 16" aria-hidden="true"><path d="m6.5 4 4 4-4 4" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/></svg>
        </a>
        <a
          class="ph-card ph-tk-block ph-tk-click"
          data-od-id="tk-window5h"
          data-testid="token-block"
          href={tokenHref(hourlyState)}
          onclick={(event) => followToken(event, hourlyState)}
          data-nav="hourly"
          data-rd-keep-theme
          title="5h 窗口 · 查看三段明细"
        >
          <div class="ph-tk-bk-head" data-od-id="tk-window5h-head">
            <span class="ph-tk-bk-title">5h 窗口</span>
            <span class="ph-tk-bk-range">{block.label}</span>
            <span class="ph-tk-bk-remain">剩 {block.remain}</span>
            <span class="ph-tk-go">看明细<svg class="ph-tk-chev sm" viewBox="0 0 16 16" aria-hidden="true"><path d="m6.5 4 4 4-4 4" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"/></svg></span>
            <div class="ph-tk-bk-stats" data-od-id="tk-window5h-stats">
              <span class="ph-tk-bk-stat"><i>已用</i><b data-bk-used>{block.used}</b><em data-bk-used-cost>{block.usedCost}</em></span>
              <span class="ph-tk-bk-stat"><i>burn</i><b data-bk-burn>{block.burn}</b><em data-bk-burn-cost>{block.burnCost}</em></span>
              <span class="ph-tk-bk-stat"><i>预测</i><b data-bk-pred>{block.predicted}</b><em data-bk-pred-cost>{block.predictedCost}</em></span>
            </div>
          </div>
          <div class="ph-tk-bk-hours" aria-hidden="true">
            {#each block.hours as hour (hour.label)}
              <span class="ph-tk-bk-cell" title={hour.title}><i class:empty={hour.empty} style={`height:${hour.height}`}></i><em>{hour.short}</em></span>
            {/each}
          </div>
        </a>
        <MainChart {snapshot} {range} {source} />
      </div>
    {:else}
      <div class="ph-tk-overview">
        <div class="ph-card ph-tk-state" role="status">
          {#if failure}
            <span class="ph-tk-state-title">Token 数据不可用</span>
            <span class="ph-tk-state-sub">{failure}</span>
            <button type="button" class="ph-btn" onclick={onRetry}>重试</button>
          {:else}
            <span class="ph-tk-state-title">{loading ? "加载 Token 用量…" : "暂无 Token 数据 · —"}</span>
          {/if}
        </div>
      </div>
    {/if}

    <div class="ph-tk-status" data-testid="token-status" title={leftTitle} data-od-id="tk-status">
      <span class="left" data-status-left aria-live="polite">{leftText}</span>
      <span class="right" data-status-right>{rightText}</span>
    </div>
  </div>
</div>

<style>
  .ph-tk-head-act .ph-btn.spinning .ic { animation: ph-tk-spin 0.7s linear infinite; }
  @keyframes ph-tk-spin { to { transform: rotate(360deg); } }
  .ph-tk-state { padding: 18px 12px; display: flex; flex-direction: column; gap: 6px; align-items: center; text-align: center; }
  .ph-tk-state-title { font-size: 12.5px; font-weight: 650; color: var(--ink); }
  .ph-tk-state-sub { font-size: 11.5px; line-height: 1.5; color: var(--ink-3); overflow-wrap: anywhere; }
</style>
