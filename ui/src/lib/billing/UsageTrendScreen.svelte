<script lang="ts">
  /// 用量趋势详情（原型 billing--usage-chart）：范围切换、悬浮/拖动读数、null 断线、选中桶明细与模型分布。
  import type { UsageBucket, UsageView } from "./types";
  import { RANGE_LABEL } from "./types";
  import { RANGE_OPTIONS } from "./providers";
  import { usageAxis, usageBucketLabel, usageCurve, usagePeakIndex } from "./usage";
  import type { UsagePoint } from "./usage";
  import { formatCount, formatTokensCompact, formatTokensShort, formatUsd } from "./format";
  import Icon from "./Icon.svelte";
  import BillingLink from "./BillingLink.svelte";
  import BillingToast from "./BillingToast.svelte";

  let {
    usage = null,
    title = "Ollama",
    activeRange = "24h",
    onrange,
    onrefresh,
    ontoast,
    toastText = null,
  }: {
    usage?: UsageView | null;
    title?: string;
    activeRange?: string;
    onrange: (range: string) => void;
    onrefresh: () => Promise<unknown>;
    ontoast: (message: string) => void;
    toastText?: string | null;
  } = $props();

  const CHART_H = 80;
  let plotWidth = $state(0);
  let activeIndex = $state<number | null>(null);
  let refreshing = $state(false);
  let lastKey = "";

  const width = $derived(Math.max(240, Math.round(plotWidth || 392)));
  const curve = $derived(usage ? usageCurve(usage.buckets, width, CHART_H) : usageCurve([], width, CHART_H));
  const axis = $derived(usage ? usageAxis(usage) : { from: "—", to: "—" });
  const active = $derived(activeIndex == null ? null : (curve.points.find((point) => point.index === activeIndex) ?? null));
  const activeLabel = $derived(active && usage ? usageBucketLabel(active, usage.granularity) : "");
  const summary = $derived(
    usage
      ? `合计 ${formatCount(usage.totals.request_count)} 次 · 入 ${formatTokensShort(usage.totals.input_tokens)}`
      : "—",
  );
  const plotKey = $derived(usage ? `${usage.range}|${usage.from_ms}|${usage.until_ms}|${usage.buckets.length}` : "none");

  $effect(() => {
    if (plotKey === lastKey) return;
    lastKey = plotKey;
    activeIndex = usage ? usagePeakIndex(usage.buckets) : null;
  });

  const detailIndex = $derived(activeIndex ?? curve.last?.index ?? null);
  const detailBucket = $derived<UsageBucket | null>(
    usage && detailIndex != null ? (usage.buckets[detailIndex] ?? null) : null,
  );
  const isActive = $derived(activeIndex != null);

  function tokenSum(value: { input_tokens: number; output_tokens: number; cached_input_tokens: number }): number {
    return value.input_tokens + value.output_tokens + value.cached_input_tokens;
  }

  const models = $derived.by(() => {
    const groups = detailBucket?.groups ?? [];
    if (groups.length === 0) return [];
    const ranked = [...groups].sort((a, b) => tokenSum(b) - tokenSum(a)).slice(0, 3);
    const total = ranked.reduce((sum, item) => sum + tokenSum(item), 0);
    const max = Math.max(...ranked.map((item) => tokenSum(item)), 0);
    return ranked.map((item) => {
      const tokens = tokenSum(item);
      const share = total > 0 ? tokens / total : 0;
      return {
        label: item.label,
        width: max > 0 ? ((tokens / max) * 100).toFixed(1) : "0",
        share: `${Math.round(share * 100)}%`,
        value: formatTokensCompact(tokens),
      };
    });
  });

  /// 取最近的已知真实桶；离得太远或落在 null 缺口上则清掉高亮（读数只报真实桶值）。
  function inspect(event: PointerEvent): void {
    if (!curve.hasData) return;
    const host = event.currentTarget as HTMLElement;
    const svg = host.querySelector("svg");
    if (!svg) return;
    const rect = svg.getBoundingClientRect();
    if (rect.width <= 0) return;
    const x = ((event.clientX - rect.left) / rect.width) * width;
    let nearest: UsagePoint | null = null;
    let distance = Infinity;
    for (const point of curve.points) {
      const delta = Math.abs(point.x - x);
      if (delta < distance) {
        distance = delta;
        nearest = point;
      }
    }
    activeIndex = nearest && distance <= 24 ? nearest.index : null;
  }

  async function refreshNow(): Promise<void> {
    if (refreshing) return;
    refreshing = true;
    ontoast("正在刷新用量…");
    const next = await onrefresh();
    refreshing = false;
    ontoast(next ? "已刷新用量 · 刚刚更新" : "刷新失败 · 请稍后重试");
  }
</script>

<div class="rd rd-billing" data-view="billing/usage-chart" data-od-id="uc-root">
  <div class="bt-view" data-od-id="uc-view">
    <header class="bt-bar" data-od-id="uc-bar">
      <BillingLink to="ollama" class="bt-back" title="返回 Ollama 详情" ariaLabel="返回 Ollama 详情" anchorId="uc-back">
        <Icon name="chevron-left" size={13} /><span>{title}</span>
      </BillingLink>
      <h2 class="bt-h2" data-od-id="uc-title">用量趋势</h2>
      <span class="bt-count" data-od-id="uc-count">{title} · 含用量明细</span>
      <button
        type="button"
        class="bt-iconbtn bt-push"
        class:is-spinning={refreshing}
        aria-label="刷新用量"
        title="刷新用量"
        disabled={refreshing}
        onclick={refreshNow}
        data-od-id="uc-refresh"
      ><Icon name="refresh" size={14} /></button>
    </header>

    <section class="bt-card bt-chartcard" aria-label="请求趋势图" data-od-id="uc-chartcard">
      <div class="bt-chead" data-od-id="uc-chead">
        <span class="bt-ctitle" data-od-id="uc-ctitle">请求趋势</span>
        <div class="bt-seg" role="tablist" aria-label="统计范围" data-od-id="uc-range">
          {#each RANGE_OPTIONS as option (option.id)}
            <button
              type="button"
              role="tab"
              class:on={activeRange === option.id}
              aria-selected={activeRange === option.id}
              data-range={option.id}
              onclick={() => onrange(option.id)}
              data-od-id={`uc-range-${option.id}`}
            >{option.label}</button>
          {/each}
        </div>
        <span class="bt-cmeta" data-od-id="uc-summary">{summary}</span>
      </div>
      <div
        class="bt-plot"
        role="group"
        aria-label="请求趋势交互图"
        data-od-id="uc-plot"
        bind:clientWidth={plotWidth}
        onpointermove={inspect}
        onpointerdown={inspect}
        onpointerleave={() => (activeIndex = null)}
        onpointercancel={() => (activeIndex = null)}
      >
        <div class="bt-readout" data-testid="usage-readout">
          <span>峰值 <b>{curve.hasData ? formatCount(curve.max) : "—"}</b> 次</span>
          <span class="sp"></span>
          {#if active && usage}
            <span class="bt-picked" data-testid="usage-picked" title={activeLabel}>{activeLabel} · <b>{formatCount(active.value)}</b> 次</span>
          {:else if curve.last && usage}
            <span class="bt-picked" data-testid="usage-picked">最新 {usageBucketLabel(curve.last, usage.granularity)} · <b>{formatCount(curve.last.value)}</b> 次</span>
          {/if}
        </div>
        <svg
          class="bt-trend"
          width={width}
          height={CHART_H}
          viewBox={`0 0 ${width} ${CHART_H}`}
          role="img"
          aria-label={usage && curve.hasData ? `近 ${RANGE_LABEL[activeRange] ?? activeRange} 请求趋势：峰值 ${formatCount(curve.max)} 次` : "请求趋势：暂无有效桶点"}
        >
          <defs>
            <linearGradient id="bt-grad" x1="0" y1="0" x2="0" y2="1">
              <stop offset="0%" class="fill-top" />
              <stop offset="70%" class="fill-mid" />
              <stop offset="100%" class="fill-bottom" />
            </linearGradient>
          </defs>
          <line class="baseline" x1="0" x2={width} y1={CHART_H - 5} y2={CHART_H - 5} />
          {#each curve.areas as d, index (index)}
            <path d={d} fill="url(#bt-grad)" />
          {/each}
          {#each curve.lines as d, index (index)}
            <path class="line" d={d} />
          {/each}
          {#each curve.dots as dot (dot.index)}
            <circle class="point" cx={dot.x.toFixed(2)} cy={dot.y.toFixed(2)} r="2" />
          {/each}
          {#if curve.last}
            <circle class="last-halo" cx={curve.last.x.toFixed(2)} cy={curve.last.y.toFixed(2)} r="5.2" />
            <circle class="last-dot" cx={curve.last.x.toFixed(2)} cy={curve.last.y.toFixed(2)} r="2.4" />
          {/if}
          {#if active}
            <line class="crosshair" x1={active.x.toFixed(2)} x2={active.x.toFixed(2)} y1="2" y2={CHART_H - 5} />
            <circle class="active-dot" cx={active.x.toFixed(2)} cy={active.y.toFixed(2)} r="3.4" />
          {/if}
        </svg>
      </div>
      <div class="bt-axis" data-od-id="uc-axis"><span>{axis.from}</span><span>{axis.to}</span></div>
      <div class="bt-legend" data-od-id="uc-legend">
        <span class="key"><i class="dotk"></i>真实桶点</span><span class="key"><i class="dash"></i>null 断线</span><span class="key">悬浮或按住拖动读数</span>
      </div>
    </section>

    <section class="bt-card bt-detailcard" aria-live="polite" aria-label="选中桶读数" data-od-id="uc-detail">
      {#if !usage || !detailBucket || detailIndex == null}
        <div class="bt-dheadline"><span class="bt-dtitle">选中桶</span><span class="bt-dtag zero">无数据</span></div>
        <p class="bt-zero-note">当前范围没有可用桶点。</p>
      {:else if detailBucket.metrics == null}
        <div class="bt-dheadline">
          <span class="bt-dtitle">{isActive ? "选中桶" : "最新桶"} · {usageBucketLabel(detailBucket, usage.granularity)}</span>
          <span class="bt-dtag zero">null · 断线</span>
        </div>
        <p class="bt-zero-note">该桶无数据（null）：折线在此断开，不补 0、不插值；读数只报真实桶值，因此悬浮不会停在这一桶。</p>
      {:else if detailBucket.metrics.request_count === 0}
        <div class="bt-dheadline">
          <span class="bt-dtitle">{isActive ? "选中桶" : "最新桶"} · {usageBucketLabel(detailBucket, usage.granularity)}</span>
          <span class="bt-dtag zero">真实 0 桶</span>
        </div>
        <p class="bt-zero-note">该桶没有请求：0 是有效基线点，折线落回基线，不是缺失。</p>
        <div class="bt-metrics">
          <div class="bt-metric"><span>请求</span><b>0</b></div>
          <div class="bt-metric"><span>输入</span><b>0</b></div>
          <div class="bt-metric"><span>输出</span><b>0</b></div>
          <div class="bt-metric"><span>缓存输入</span><b>0</b></div>
        </div>
      {:else}
        {@const metrics = detailBucket.metrics}
        {@const totalTokens = tokenSum(metrics)}
        {@const pct = curve.max > 0 ? Math.round((metrics.request_count / curve.max) * 100) : 0}
        <div class="bt-dheadline">
          <span class="bt-dtitle">{isActive ? "选中桶" : "最新桶"} · {usageBucketLabel(detailBucket, usage.granularity)}</span>
          <span class="bt-dtag">真实桶点读数</span>
        </div>
        <div class="bt-metrics">
          <div class="bt-metric"><span>请求</span><b>{formatCount(metrics.request_count)}</b></div>
          <div class="bt-metric"><span>输入</span><b>{formatTokensCompact(metrics.input_tokens)}</b></div>
          <div class="bt-metric"><span>输出</span><b>{formatTokensCompact(metrics.output_tokens)}</b></div>
          <div class="bt-metric"><span>缓存输入</span><b>{formatTokensCompact(metrics.cached_input_tokens)}</b></div>
        </div>
        <div class="bt-inlinemeta">
          <span>用量金额 <b>{formatUsd(metrics.usage_usd)}</b></span>
          <span>占峰值 <b>{pct}%</b></span>
          <span>桶内合计 <b>{formatTokensCompact(totalTokens)}</b></span>
          <span>桶位置 <b>{detailIndex + 1} / {usage.buckets.length}</b></span>
        </div>
        {#if models.length > 0}
          <div class="bt-models">
            {#each models as model (model.label)}
              <div class="bt-mrow">
                <span class="bt-mname" title={model.label}>{model.label}</span>
                <span class="bt-mbar"><i style={`width:${model.width}%`}></i></span>
                <span class="bt-mshare">{model.share}</span>
                <span class="bt-mval">{model.value}</span>
              </div>
            {/each}
          </div>
        {/if}
      {/if}
    </section>

    <section class="bt-card bt-rules" aria-label="读图口径" data-od-id="uc-rules">
      <ul>
        <li><b>0 基线</b>：确实没有请求的桶落回基线，不当作缺失。</li>
        <li><b>null 断线</b>：无数据的桶不跨缺口连线、不补 0。</li>
        <li><b>读数只报真实桶值</b>：插值只负责画顺曲线，峰值与读数取真实桶。</li>
      </ul>
    </section>
  </div>
  <BillingToast variant="billing" text={toastText} anchorId="uc-toast" />
</div>
