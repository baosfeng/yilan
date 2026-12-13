<script lang="ts">
  import type { TokenBucket, TokenSnapshot } from "./types";
  import { RANGE_LABEL, usageTotal } from "./types";
  import {
    deltaText,
    formatCount,
    formatRate,
    formatShare,
    formatTokensShort,
  } from "./format";
  import { FAMILY } from "./charts/palette";
  import Ring from "./charts/Ring.svelte";
  import Sparkline from "./charts/Sparkline.svelte";
  import TokenBars from "./charts/TokenBars.svelte";
  import Segmented from "./Segmented.svelte";

  let {
    snapshot,
    onOpenCache,
    onOpenHourly,
    onOpenTrend,
    onOpenBucket,
  }: {
    snapshot: TokenSnapshot;
    onOpenCache: () => void;
    onOpenHourly: () => void;
    onOpenTrend: () => void;
    onOpenBucket: (index: number) => void;
  } = $props();

  /// 主图三个开关：主序列（今日/昨日）、形态（堆叠/对比）、指标（token/请求数）。
  let primary = $state<"current" | "previous">("current");
  let mode = $state<"stacked" | "compare">("stacked");
  let metric = $state<"tokens" | "requests">("tokens");

  const total = $derived(usageTotal(snapshot.totals.usage));
  const previousTotal = $derived(usageTotal(snapshot.previous.usage));
  /// 空窗口（无任何事件）：所有数字退化为「—」，只有空列与说明，不补 0。
  const hasData = $derived(total > 0 || snapshot.totals.requests > 0);
  const totalDelta = $derived(deltaText(total, previousTotal));
  const rangeLabel = $derived(RANGE_LABEL[snapshot.range as keyof typeof RANGE_LABEL] ?? "今日");
  /// 今日按「小时」比昨日同时段；7/30 天按「天」比前一个等长周期，按钮文案随口径走。
  const isTodayRange = $derived((snapshot.range as string) === "today");
  const primaryLabel = $derived(isTodayRange ? "今日" : "本期");
  const previousLabel = $derived(isTodayRange ? "昨日" : "上期");

  const families = $derived([
    {
      key: "uncached_in",
      label: "未缓存输入",
      color: "var(--blue)",
      value: snapshot.totals.usage.uncached_in,
      spark: snapshot.sparklines.uncached_in,
      share: total > 0 ? snapshot.totals.usage.uncached_in / total : null,
    },
    {
      key: "output",
      label: "输出",
      color: "var(--green)",
      value: snapshot.totals.usage.output,
      spark: snapshot.sparklines.output,
      share: total > 0 ? snapshot.totals.usage.output / total : null,
    },
    {
      key: "cache_read",
      label: "缓存读",
      color: "var(--violet)",
      value: snapshot.totals.usage.cache_read,
      spark: snapshot.sparklines.cache_read,
      share: total > 0 ? snapshot.totals.usage.cache_read / total : null,
    },
    {
      key: "requests",
      label: "请求数",
      color: "var(--amber)",
      value: snapshot.totals.requests,
      spark: snapshot.sparklines.requests,
      share: null,
    },
  ]);

  /// 「昨日」主序列：把每桶的 previous 抬成 usage，其余口径不变（null 仍是空列）。
  const chartBuckets = $derived<TokenBucket[]>(
    primary === "previous"
      ? snapshot.series.map((bucket) => ({ ...bucket, usage: bucket.previous, previous: null }))
      : snapshot.series,
  );

  const cacheRate = $derived(snapshot.cache_hit_rate);
  const savedRatio = $derived.by(() => {
    const usage = snapshot.totals.usage;
    if (usage.cache_read <= 0 || usage.uncached_in <= 0) return null;
    return usage.cache_read / usage.uncached_in;
  });
</script>

<div class="screen" data-screen="overview" data-testid="token-overview">
  <div class="hero card">
    <div class="hero-main">
      <span class="hero-label">总 Token · {rangeLabel}</span>
      <span class="hero-value">{hasData ? formatTokensShort(total) : "—"}{#if hasData}<em>tok</em>{/if}</span>
    </div>
    <div class="hero-side">
      <span class="delta" class:up={totalDelta.tone === "up"} class:down={totalDelta.tone === "down"}>
        较上一周期 {totalDelta.text}
      </span>
      <span class="hero-sub">
        {hasData ? formatCount(snapshot.totals.requests) : "—"} 请求 · {formatRate(cacheRate)} 命中
      </span>
    </div>
  </div>

  <div class="families">
    {#each families as family (family.key)}
      <div class="fam card">
        <div class="fam-text">
          <span class="fam-label">{family.label}</span>
          {#if family.key === "requests"}
            <span class="fam-value">{hasData ? formatCount(family.value) : "—"}</span>
            <span class="fam-share">{hasData ? "窗口内请求" : "无数据 · —"}</span>
          {:else}
            <span class="fam-value">{hasData ? formatTokensShort(family.value) : "—"}</span>
            <span class="fam-share">{hasData ? `占总量 ${formatShare(family.share)}` : "无数据 · —"}</span>
          {/if}
        </div>
        <Sparkline values={family.spark} tone={family.color} width={74} height={24} />
      </div>
    {/each}
  </div>

  <button type="button" class="cache-strip card" onclick={onOpenCache} data-testid="cache-strip">
    <Ring value={cacheRate} size={30} stroke={3.2} />
    <span class="cache-rate">{formatRate(cacheRate)}</span>
    <span class="cache-label">缓存命中率</span>
    <span class="cache-parts">
      缓存读 <b>{hasData ? formatTokensShort(snapshot.totals.usage.cache_read) : "—"}</b>
      · 未缓存 <b>{hasData ? formatTokensShort(snapshot.totals.usage.uncached_in) : "—"}</b>
      · 节省 <b>{savedRatio == null ? "—" : `${savedRatio.toFixed(1)}×`}</b>
    </span>
    <svg class="chev" viewBox="0 0 16 16" aria-hidden="true">
      <path d="m6.5 4 4 4-4 4" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" />
    </svg>
  </button>

  <div class="chart-card card">
    <div class="chart-head">
      <span class="chart-title">用量走势</span>
      <Segmented
        options={[{ id: "current", label: primaryLabel }, { id: "previous", label: previousLabel }]}
        value={primary}
        compact
        disabled={mode === "compare"}
        ariaLabel="主序列"
        onchange={(id) => (primary = id as "current" | "previous")}
      />
      <button type="button" class="tiny" onclick={() => (mode = mode === "stacked" ? "compare" : "stacked")}>
        {mode === "stacked" ? "堆叠" : "对比"}
      </button>
      <button type="button" class="tiny" class:active={metric === "requests"} onclick={() => (metric = metric === "tokens" ? "requests" : "tokens")}>
        {metric === "tokens" ? "Token" : "请求数"}
      </button>
      <button type="button" class="link" onclick={onOpenHourly}>按小时三段 ›</button>
      <button type="button" class="link trend" onclick={onOpenTrend}>14 天 ›</button>
    </div>
    <div class="chart-body">
      <TokenBars buckets={chartBuckets} {mode} {metric} height={96} onbar={onOpenBucket} />
    </div>
    <div class="chart-foot">
      {#if mode === "compare"}
        <span class="key"><i class="dot cur"></i>本期</span>
        <span class="key"><i class="dot prev"></i>上期</span>
      {:else}
        {#each FAMILY as family (family.key)}
          <span class="key"><i class="dot" style:background={family.color}></i>{family.label}</span>
        {/each}
      {/if}
      <span class="hint">每柱可点开明细</span>
    </div>
  </div>
</div>

<style>
  .screen {
    height: 385px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .card {
    background: var(--card);
    border: 1px solid var(--line);
    border-radius: 10px;
  }

  .hero {
    flex: 0 0 46px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 4px 10px;
  }

  .hero-main {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }

  .hero-label {
    font-size: 9.5px;
    color: var(--ink-3);
  }

  .hero-value {
    font-size: 19px;
    font-weight: 680;
    line-height: 1.05;
    font-variant-numeric: tabular-nums;
    letter-spacing: -0.2px;
  }

  .hero-value em {
    font-style: normal;
    font-size: 9.5px;
    font-weight: 500;
    color: var(--ink-3);
    margin-left: 3px;
  }

  .hero-side {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 2px;
    min-width: 0;
  }

  .delta {
    font-size: 10px;
    color: var(--ink-2);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .delta.up { color: var(--amber); }
  .delta.down { color: var(--green); }

  .hero-sub {
    font-size: 9.5px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .families {
    flex: 0 0 122px;
    display: grid;
    grid-template-columns: 1fr 1fr;
    grid-template-rows: 1fr 1fr;
    gap: 4px;
  }

  .fam {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 4px 10px;
    min-width: 0;
  }

  .fam-text {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }

  .fam-label {
    font-size: 9.5px;
    color: var(--ink-3);
  }

  .fam-value {
    font-size: 14.5px;
    font-weight: 650;
    line-height: 1.1;
    font-variant-numeric: tabular-nums;
  }

  .fam-share {
    font-size: 9px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }

  .cache-strip {
    flex: 0 0 42px;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 10px;
    width: 100%;
    font: inherit;
    color: inherit;
    text-align: left;
    cursor: pointer;
  }

  .cache-strip:hover {
    border-color: color-mix(in srgb, var(--violet) 35%, var(--line));
    background: color-mix(in srgb, var(--violet) 5%, var(--card));
  }

  .cache-strip:focus-visible {
    outline: 2px solid color-mix(in srgb, var(--blue) 55%, transparent);
    outline-offset: 1px;
  }

  .cache-rate {
    font-size: 16px;
    font-weight: 680;
    font-variant-numeric: tabular-nums;
    min-width: 52px;
  }

  .cache-label {
    font-size: 9.5px;
    color: var(--ink-3);
    margin-left: -4px;
  }

  .cache-parts {
    margin-left: auto;
    font-size: 9.5px;
    color: var(--ink-2);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .cache-parts b {
    font-weight: 600;
    color: var(--ink);
  }

  .chev {
    width: 12px;
    height: 12px;
    color: var(--ink-3);
    flex: 0 0 auto;
  }

  .chart-card {
    flex: 1 1 auto;
    min-height: 0;
    display: flex;
    flex-direction: column;
    padding: 5px 8px 4px;
  }

  .chart-head {
    flex: 0 0 auto;
    display: flex;
    align-items: center;
    gap: 4px;
    height: 18px;
  }

  .chart-title {
    font-size: 10px;
    font-weight: 600;
    margin-right: 2px;
  }

  .tiny {
    appearance: none;
    border: 1px solid var(--line);
    background: var(--card);
    color: var(--ink-2);
    font: inherit;
    font-size: 9px;
    line-height: 1;
    height: 18px;
    padding: 0 6px;
    border-radius: 5px;
    cursor: pointer;
    white-space: nowrap;
  }

  .tiny:hover {
    color: var(--ink);
    border-color: color-mix(in srgb, var(--blue) 30%, var(--line));
  }

  .tiny.active {
    color: var(--blue);
    border-color: color-mix(in srgb, var(--blue) 40%, var(--line));
    background: color-mix(in srgb, var(--blue) 8%, var(--card));
  }

  .link {
    appearance: none;
    border: 0;
    background: transparent;
    color: var(--blue);
    font: inherit;
    font-size: 9px;
    padding: 0 2px;
    height: 18px;
    cursor: pointer;
    white-space: nowrap;
  }

  .link.trend { margin-left: auto; }

  .chart-body {
    flex: 1 1 auto;
    min-height: 0;
  }

  .chart-foot {
    flex: 0 0 14px;
    display: flex;
    align-items: center;
    gap: 9px;
    font-size: 8.5px;
    color: var(--ink-3);
  }

  .key {
    display: inline-flex;
    align-items: center;
    gap: 3px;
  }

  .dot {
    width: 6px;
    height: 6px;
    border-radius: 2px;
    display: inline-block;
    background: var(--ink-3);
  }

  .dot.cur { background: var(--blue); }
  .dot.prev { background: var(--ink-3); opacity: 0.55; }

  .hint { margin-left: auto; }
</style>
