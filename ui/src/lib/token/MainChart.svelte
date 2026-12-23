<script lang="ts">
  import { onDestroy } from "svelte";
  import type { TokenRange, TokenSnapshot } from "./types";
  import { usageTotal } from "./types";
  import { formatTokensCN } from "./format";
  import {
    buildMainBars,
    bucketLabel,
    chartAxis,
    type MainChartMetric,
    type MainChartMode,
    type MainChartPrimary,
  } from "./viewModel";
  import { trendLinkRange, type TokenNavState } from "./routes";
  import { followToken, navigateToken, tokenHref } from "./links";

  let { snapshot, range, source }: { snapshot: TokenSnapshot; range: TokenRange; source: string } = $props();

  let primary = $state<MainChartPrimary>("current");
  let mode = $state<MainChartMode>("stacked");
  let metric = $state<MainChartMetric>("tokens");
  let hint = $state("每柱可点开明细");
  let pick = $state<number | null>(null);
  let timer: ReturnType<typeof setTimeout> | undefined;

  const series = $derived(snapshot.series);
  const bars = $derived(buildMainBars({ series, range, mode, metric, primary }));
  const axis = $derived(chartAxis(range, series.map((bucket) => bucketLabel(bucket.label, range))));
  const primaryLabels = $derived(range === "today" ? ["今日", "昨日"] : ["本期", "上期"]);
  const hourlyState: TokenNavState = $derived({ view: "hourly", range, source });
  const trendState: TokenNavState = $derived({ view: "trend", range: trendLinkRange(range), source });
  const primaryOptions = $derived([
    { id: "current" as const, label: primaryLabels[0] },
    { id: "previous" as const, label: primaryLabels[1] },
  ]);

  function barHint(index: number, tail: boolean): string {
    const bucket = series[index];
    if (!bucket) return "每柱可点开明细";
    const value = bucket.usage ? `${formatTokensCN(usageTotal(bucket.usage))} tok` : "无会话（—）";
    return `${bucketLabel(bucket.label, range)} · ${value}${tail ? " · 点击查看" : ""}`;
  }

  function enter(index: number): void {
    hint = barHint(index, true);
  }

  function leave(): void {
    if (pick === null) hint = "每柱可点开明细";
  }

  function openBucket(index: number): void {
    pick = index;
    hint = barHint(index, false);
    if (timer) clearTimeout(timer);
    timer = setTimeout(() => {
      navigateToken({ view: "bucket", range, source, bucket: index, from: "panel" });
    }, 80);
  }

  function keyBucket(event: KeyboardEvent, index: number): void {
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      openBucket(index);
    }
  }

  function setPrimary(next: MainChartPrimary): void {
    if (mode === "compare") return;
    primary = next;
  }

  function toggleMode(): void {
    mode = mode === "stacked" ? "compare" : "stacked";
  }

  function toggleMetric(): void {
    metric = metric === "tokens" ? "requests" : "tokens";
  }

  onDestroy(() => {
    if (timer) clearTimeout(timer);
  });
</script>

<div class="ph-card ph-tk-chart" data-od-id="tk-chart">
  <div class="ph-tk-chart-head" data-od-id="tk-chart-head">
    <span class="ph-tk-chart-title">用量走势</span>
    <div class="ph-seg" role="group" aria-label="主序列" data-primary-seg>
      {#each primaryOptions as item (item.id)}
        <button type="button" aria-pressed={primary === item.id} disabled={mode === "compare"} data-primary={item.id} onclick={() => setPrimary(item.id)}>{item.label}</button>
      {/each}
    </div>
    <button
      type="button"
      class="ph-tk-tiny"
      class:active={mode === "compare"}
      data-mode-toggle
      title="切换堆叠 / 对比"
      aria-pressed={mode === "compare"}
      onclick={toggleMode}
    >{mode === "stacked" ? "堆叠" : "对比"}</button>
    <button
      type="button"
      class="ph-tk-tiny"
      class:active={metric === "requests"}
      data-metric-toggle
      title="切换指标：Token / 请求数"
      aria-pressed={metric === "requests"}
      onclick={toggleMetric}
    >{metric === "tokens" ? "Token" : "请求数"}</button>
    <a class="ph-tk-link" href={tokenHref(hourlyState)} onclick={(event) => followToken(event, hourlyState)} data-nav="hourly" data-rd-keep-theme data-od-id="tk-link-hourly" title="三段明细">按小时三段 ›</a>
    <a class="ph-tk-link trend" href={tokenHref(trendState)} onclick={(event) => followToken(event, trendState)} data-nav="trend-days" data-rd-keep-theme data-od-id="tk-link-trend" title="天趋势明细">14 天 ›</a>
  </div>
  <div class="ph-tk-chart-body">
    <svg class="ph-tk-bars" viewBox="0 0 392 72" preserveAspectRatio="none" role="img" aria-label="Token 用量走势（按桶堆叠柱，点击柱查看单桶详情）" data-bars data-od-id="tk-bars">
      {#each bars as bar (bar.index)}
        {#each bar.primitives as primitive, i (`${bar.index}-${primitive.key}-${i}`)}
          <rect
            class={primitive.className}
            x={primitive.x}
            y={primitive.y}
            width={primitive.width}
            height={primitive.height}
            rx={primitive.rx}
            fill={primitive.fill}
            opacity={primitive.opacity}
          />
        {/each}
        <rect
          class="bar-hit"
          class:sel={pick === bar.index}
          x={bar.hitX}
          y="0"
          width={bar.hitW}
          height="72"
          fill="transparent"
          data-bar={bar.index}
          role="link"
          tabindex="0"
          aria-label={bar.ariaLabel}
          onmouseenter={() => enter(bar.index)}
          onmouseleave={leave}
          onfocus={() => enter(bar.index)}
          onblur={leave}
          onclick={() => openBucket(bar.index)}
          onkeydown={(event) => keyBucket(event, bar.index)}
        />
      {/each}
    </svg>
    <div class="ph-tk-axis" data-bars-axis>
      {#each axis as label, i (`${label}-${i}`)}
        <span class:now={i === axis.length - 1}>{label}</span>
      {/each}
    </div>
  </div>
  <div class="ph-tk-chart-foot" data-od-id="tk-chart-foot">
    <span data-keys style="display:inline-flex;align-items:center;gap:8px">
      {#if mode === "compare"}
        <span class="ph-tk-key"><i style="background:var(--accent)"></i>本期</span>
        <span class="ph-tk-key"><i style="background:var(--ink-3);opacity:.45"></i>上期</span>
      {:else}
        <span class="ph-tk-key"><i style="background:var(--accent)"></i>未缓存输入</span>
        <span class="ph-tk-key"><i style="background:var(--success-fill)"></i>输出</span>
        <span class="ph-tk-key"><i style="background:var(--purple-fill)"></i>缓存读</span>
      {/if}
    </span>
    <span class="ph-tk-foot-hint" data-foot-hint aria-live="polite">{hint}</span>
    {#if snapshot.unpriced_models.length > 0}
      <span class="ph-tk-warn" title={snapshot.unpriced_models.join(" / ")}>未定价 {snapshot.unpriced_models.length} 个模型</span>
    {/if}
  </div>
</div>
