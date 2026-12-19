<script lang="ts">
  import type { TokenBucket, TokenSnapshot } from "./types";
  import { RANGE_LABEL, costValue, usageTotal } from "./types";
  import {
    deltaText,
    formatCost,
    formatCostRate,
    formatCount,
    formatDuration,
    formatRate,
    formatRatePerMin,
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
  /// 主图高度跟随 chart-body 实际可用高度：svg = TOP(6) + height + AXIS(17)，避免窄面板里坐标轴压到图例。
  let chartBodyH = $state(0);
  const chartBarH = $derived(Math.max(24, Math.round(chartBodyH) - 23));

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

  /// 成本口径：金额取自后端定价表；币种默认 USD（本轮不做切换）。
  const currency = $derived(snapshot.cost_currency || "USD");
  const cost = $derived(costValue(snapshot.cost));
  const cacheSaved = $derived(snapshot.cost ? snapshot.cost.cache_saved : null);
  const unpriced = $derived(snapshot.unpriced_models);

  /// 5 小时滚动窗口：已用 / burn rate / 块结束预测 + 块内逐小时。
  const block = $derived(snapshot.blocks);
  const blockHasData = $derived(block.totals.requests > 0);
  const blockMax = $derived(
    Math.max(1, ...block.hours.map((hour) => (hour.usage ? usageTotal(hour.usage) : 0))),
  );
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
        成本 {formatCost(cost, currency)} · {hasData ? formatCount(snapshot.totals.requests) : "—"} 请求 · {formatRate(cacheRate)} 命中
      </span>
    </div>
  </div>

  <div class="families">
    {#each families as family (family.key)}
      <div class="fam card">
        <div class="fam-text">
          <span class="fam-label">{family.label}</span>
          <span class="fam-line">
            {#if family.key === "requests"}
              <span class="fam-value">{hasData ? formatCount(family.value) : "—"}</span>
              <span class="fam-share">{hasData ? "窗口内请求" : "无数据 · —"}</span>
            {:else}
              <span class="fam-value">{hasData ? formatTokensShort(family.value) : "—"}</span>
              <span class="fam-share">{hasData ? `占总量 ${formatShare(family.share)}` : "无数据 · —"}</span>
            {/if}
          </span>
        </div>
        <Sparkline values={family.spark} tone={family.color} width={70} height={26} />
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
      · 节省 <b>{formatCost(cacheSaved, currency)}</b>
      {#if savedRatio != null}<span class="ratio">{savedRatio.toFixed(1)}×</span>{/if}
    </span>
    <svg class="chev" viewBox="0 0 16 16" aria-hidden="true">
      <path d="m6.5 4 4 4-4 4" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" />
    </svg>
  </button>

  <div class="block card" data-testid="token-block">
    <div class="bk-head">
      <span class="bk-title">5h 窗口</span>
      <span class="bk-range">{block.label}</span>
      <span class="bk-remain">剩 {formatDuration(block.remaining_ms)}</span>
      <div class="bk-stats">
        <span class="bk-stat">
          <i>已用</i>
          <b>{blockHasData ? formatTokensShort(usageTotal(block.totals.usage)) : "—"}</b>
          <em>{block.totals.cost == null ? "—" : formatCost(block.totals.cost, currency)}</em>
        </span>
        <span class="bk-stat">
          <i>burn</i>
          <b>{formatRatePerMin(block.burn_tokens_per_min)}/min</b>
          <em>{formatCostRate(block.burn_cost_per_hour, currency)}</em>
        </span>
        <span class="bk-stat">
          <i>预测</i>
          <b>{block.projected_tokens == null ? "—" : formatTokensShort(block.projected_tokens)}</b>
          <em>{block.projected_cost == null ? "—" : formatCost(block.projected_cost, currency)}</em>
        </span>
      </div>
    </div>
    <div class="bk-hours" aria-hidden="true">
      {#each block.hours as hour (hour.start_ms)}
        {@const value = hour.usage ? usageTotal(hour.usage) : 0}
        <span class="bk-cell" title={`${hour.label} · ${hour.usage ? `${formatTokensShort(value)} tok` : "无数据"}`}>
          <i
            class:empty={!hour.usage}
            style:height={`${hour.usage ? Math.max(3, Math.round((value / blockMax) * 14)) : 2}px`}
          ></i>
          <em>{hour.label.slice(0, 2)}</em>
        </span>
      {/each}
    </div>
  </div>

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
    <div class="chart-body" bind:clientHeight={chartBodyH}>
      <!-- 主图高度按 chart-body 实际高度自适应（M18 窄面板下不再压到图例）。 -->
      <TokenBars buckets={chartBuckets} {mode} {metric} height={chartBarH} onbar={onOpenBucket} />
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
      <span class="foot-hint">每柱可点开明细</span>
      {#if unpriced.length > 0}
        <span class="warn" title={unpriced.join(" / ")}>未定价 {unpriced.length} 个模型</span>
      {/if}
    </div>
  </div>
</div>

<style>
  .screen {
    height: 100%;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .card {
    background: var(--card);
    border: 0.5px solid var(--hairline);
    border-radius: var(--r-card);
  }

  .hero {
    flex: 0 0 auto;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 3px 10px;
  }

  .hero-main {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }

  .hero-label {
    font-size: 11px;
    line-height: 1.2;
    color: var(--ink-2);
    white-space: nowrap;
  }

  .hero-value {
    font-family: var(--font-num);
    font-size: 21px;
    font-weight: 680;
    line-height: 1.03;
    font-variant-numeric: tabular-nums;
    letter-spacing: -0.02em;
    white-space: nowrap;
  }

  .hero-value em {
    font-style: normal;
    font-family: var(--font-ui);
    font-size: 11.5px;
    font-weight: 500;
    color: var(--ink-3);
    margin-left: 4px;
  }

  .hero-side {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 1px;
    min-width: 0;
  }

  .delta {
    font-size: 11px;
    line-height: 1.3;
    font-weight: 500;
    color: var(--ink-2);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .delta.up { color: var(--warning); }
  .delta.down { color: var(--success); }

  .hero-sub {
    font-size: 11px;
    line-height: 1.25;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .families {
    flex: 0 0 auto;
    display: grid;
    grid-template-columns: 1fr 1fr;
    grid-template-rows: 1fr 1fr;
    gap: 3px;
  }

  .fam {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 4px;
    padding: 3px 10px;
    min-width: 0;
  }

  .fam-text {
    display: flex;
    flex-direction: column;
    gap: 0;
    min-width: 0;
  }

  .fam-label {
    font-size: 11px;
    line-height: 1.15;
    color: var(--ink-3);
    white-space: nowrap;
  }

  .fam-line {
    display: flex;
    align-items: baseline;
    gap: 6px;
    min-width: 0;
  }

  .fam-value {
    font-family: var(--font-num);
    font-size: 16px;
    font-weight: 650;
    line-height: 1.05;
    letter-spacing: -0.01em;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .fam-share {
    font-size: 11px;
    line-height: 1.2;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .cache-strip {
    flex: 0 0 auto;
    min-height: 32px;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 3px 10px;
    width: 100%;
    font: inherit;
    color: inherit;
    text-align: left;
    cursor: pointer;
  }

  .cache-strip:hover {
    border-color: color-mix(in srgb, var(--purple) 35%, var(--hairline));
    background: color-mix(in srgb, var(--purple) 5%, var(--card));
  }

  .cache-strip:focus-visible {
    outline: 2px solid color-mix(in srgb, var(--accent) 55%, transparent);
    outline-offset: 1px;
  }

  .cache-rate {
    font-family: var(--font-num);
    font-size: 17px;
    font-weight: 680;
    line-height: 1;
    font-variant-numeric: tabular-nums;
    letter-spacing: -0.01em;
    min-width: 50px;
  }

  .cache-label {
    font-size: 11px;
    color: var(--ink-2);
    margin-left: 0;
    white-space: nowrap;
  }

  .cache-parts {
    flex: 1 1 auto;
    min-width: 0;
    margin-left: auto;
    font-size: 11px;
    color: var(--ink-2);
    font-variant-numeric: tabular-nums;
    white-space: normal;
    text-align: right;
    line-height: 1.25;
  }

  .cache-parts b {
    font-weight: 600;
    color: var(--ink);
  }

  .cache-parts .ratio {
    color: var(--ink-3);
    margin-left: 2px;
  }

  .chev {
    width: 14px;
    height: 14px;
    color: var(--ink-3);
    flex: 0 0 auto;
  }

  .block {
    flex: 0 0 auto;
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 4px 10px 3px;
  }

  .bk-head {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 2px 6px;
    min-width: 0;
  }

  .bk-title {
    font-size: 12px;
    line-height: 1.15;
    font-weight: 600;
    white-space: nowrap;
  }

  .bk-range {
    font-size: 11px;
    color: var(--ink-2);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .bk-remain {
    font-size: 11px;
    color: var(--ink-3);
    white-space: nowrap;
  }

  .bk-stats {
    flex: 1 1 100%;
    justify-content: space-between;
    display: flex;
    align-items: baseline;
    gap: 8px;
    min-width: 0;
  }

  .bk-stat {
    display: inline-flex;
    align-items: baseline;
    gap: 3px;
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }

  .bk-stat i {
    font-style: normal;
    font-size: 11px;
    color: var(--ink-3);
  }

  .bk-stat b {
    font-family: var(--font-num);
    font-size: 12px;
    font-weight: 620;
    color: var(--ink);
    line-height: 1.15;
  }

  .bk-stat em {
    font-style: normal;
    font-size: 11px;
    color: var(--ink-2);
  }

  .bk-hours {
    display: grid;
    grid-template-columns: repeat(5, 1fr);
    gap: 4px;
    align-items: end;
  }

  .bk-cell {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: flex-end;
    gap: 1px;
    min-width: 0;
  }

  .bk-cell i {
    width: 58%;
    border-radius: 2px;
    background: color-mix(in srgb, var(--accent) 55%, transparent);
  }

  .bk-cell i.empty {
    background: color-mix(in srgb, var(--ink-3) 16%, transparent);
  }

  .bk-cell em {
    font-style: normal;
    font-size: 11px;
    line-height: 1.1;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }

  .chart-card {
    flex: 1 1 auto;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
    padding: 3px 9px 2px;
  }

  .chart-head {
    flex: 0 0 auto;
    display: flex;
    align-items: center;
    gap: 3px;
    min-height: 22px;
  }

  .chart-title {
    font-size: 12px;
    font-weight: 600;
    margin-right: 2px;
    white-space: nowrap;
  }

  .tiny {
    appearance: none;
    border: 0.5px solid var(--hairline);
    background: var(--control);
    color: var(--ink-2);
    font: inherit;
    font-size: 11px;
    line-height: 1;
    height: 22px;
    padding: 0 6px;
    border-radius: 6px;
    cursor: pointer;
    white-space: nowrap;
  }

  .tiny:hover {
    color: var(--ink);
    border-color: var(--hairline-strong);
  }

  .tiny.active {
    color: var(--accent-ink);
    border-color: color-mix(in srgb, var(--accent) 42%, var(--hairline));
    background: var(--accent-tint);
  }

  .link {
    appearance: none;
    border: 0;
    background: transparent;
    color: var(--accent-ink);
    font: inherit;
    font-size: 11px;
    padding: 0 2px;
    height: 22px;
    border-radius: 6px;
    cursor: pointer;
    white-space: nowrap;
  }

  .link.trend { margin-left: auto; }

  .chart-body {
    flex: 1 1 auto;
    min-height: 0;
    overflow: hidden;
  }

  .chart-foot {
    flex: 0 0 auto;
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 11px;
    line-height: 1.2;
    color: var(--ink-3);
    white-space: nowrap;
  }

  .key {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }

  .dot {
    width: 6px;
    height: 6px;
    border-radius: 2px;
    display: inline-block;
    background: var(--ink-3);
  }

  .dot.cur { background: var(--accent); }
  .dot.prev { background: var(--ink-3); opacity: 0.55; }

  /* 不叫 .hint：snip/overlay.css 是全局样式，.hint 是顶部浮条（absolute 深色药丸），会串到面板里。 */
  .foot-hint { margin-left: auto; }

  .warn {
    color: var(--warning);
    white-space: nowrap;
  }
</style>
