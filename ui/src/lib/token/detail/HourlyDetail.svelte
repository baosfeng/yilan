<script lang="ts">
  import type { TokenRange, TokenSnapshot } from "../types";
  import { RANGE_LABEL, sourceDisplay } from "../types";
  import { formatCount, formatTokensShort } from "../format";
  import { seriesViews, stackedBarsModel } from "../viewModel";
  import { trendLinkRange, type TokenNavState } from "../routes";
  import { followToken, navigateToken, tokenHref } from "../links";
  import DetailFrame from "./DetailFrame.svelte";

  let {
    snapshot,
    loading,
    error,
    range,
    source,
    index,
    onRetry,
  }: {
    snapshot: TokenSnapshot | null;
    loading: boolean;
    error: string | null;
    range: TokenRange;
    source: string;
    index: number;
    onRetry: () => void;
  } = $props();

  const isHour = $derived(range === "today");
  const series = $derived(snapshot?.series ?? []);
  const views = $derived(seriesViews(series, range));
  const selected = $derived(views.length ? Math.min(Math.max(index, 0), views.length - 1) : 0);
  const current = $derived(views[selected] ?? null);
  const title = $derived(isHour ? "按小时三段" : `${RANGE_LABEL[range]}三段`);
  const ctitle = $derived(isHour ? "24 小时三段拆分" : `${RANGE_LABEL[range]}三段拆分`);
  const ctx = $derived(`${RANGE_LABEL[range]} · ${sourceDisplay(source)}`);
  const note = $derived(
    `三段互斥相加 = 窗口总量；未到的小时与无会话的${isHour ? "小时" : "天"}留空，不补 0、不插值。点击任意分桶可切换选中并进入单桶详情。`,
  );
  const back: TokenNavState = $derived({ view: "overview", range, source });
  const trendState: TokenNavState = $derived({ view: "trend", range: trendLinkRange(range), source });
  const cacheState: TokenNavState = $derived({ view: "cache", range, source });
  const distroState: TokenNavState = $derived({ view: "distro", range, source });
  const bucketState: TokenNavState = $derived({ view: "bucket", range, source, bucket: selected, from: "hourly" });

  let chartWidth = $state(0);
  const model = $derived(
    stackedBarsModel({
      series,
      range,
      width: chartWidth,
      selected,
      plotHeight: 184,
      axisHeight: 20,
      top: 6,
      maxBarWidth: 17,
      labelOffset: 14,
    }),
  );
  const activeCount = $derived(views.filter((view) => view.usage != null).length);
  const totals = $derived.by(() => {
    let cache = 0;
    let uncached = 0;
    let output = 0;
    for (const view of views) {
      if (!view.usage) continue;
      cache += view.usage.cache_read;
      uncached += view.usage.uncached_in;
      output += view.usage.output;
    }
    return { cache, uncached, output };
  });

  function select(next: number): void {
    if (next === selected) return;
    navigateToken({ view: "hourly", range, source, bucket: next });
  }
  function stepBy(dir: number): void {
    if (!views.length) return;
    const next = (selected + dir + views.length) % views.length;
    navigateToken({ view: "hourly", range, source, bucket: next });
  }
</script>

<DetailFrame view="token/detail-hourly" {title} {ctx} {back}>
  {#snippet jumps()}
    <a class="tk-linkbtn" href={tokenHref(trendState)} onclick={(event) => followToken(event, trendState)} data-nav="trend-days" data-rd-keep-theme data-od-id="tkh-jump-trend">14 天趋势 <span aria-hidden="true">›</span></a>
    <a class="tk-linkbtn" href={tokenHref(cacheState)} onclick={(event) => followToken(event, cacheState)} data-nav="cache" data-rd-keep-theme data-od-id="tkh-jump-cache">缓存命中 <span aria-hidden="true">›</span></a>
    <a class="tk-linkbtn" href={tokenHref(distroState)} onclick={(event) => followToken(event, distroState)} data-nav="distro" data-rd-keep-theme data-od-id="tkh-jump-distro">分布 <span aria-hidden="true">›</span></a>
  {/snippet}

  {#if snapshot}
    <div class="tk-body" data-od-id="tkh-body">
      <section class="tk-card tk-chartcard" aria-label="三段拆分" data-od-id="tkh-chartcard">
        <div class="tk-chead" data-od-id="tkh-chead"><span class="tk-ctitle" id="tk-ctitle">{ctitle}</span><span class="tk-csub" id="tk-active">{activeCount} / {views.length}{isHour ? " 小时有会话" : " 天有数据"}</span></div>
        <div class="tk-legend" data-od-id="tkh-legend">
          <span class="tk-key"><i style="background:var(--purple-fill)"></i>缓存读</span>
          <span class="tk-key"><i style="background:var(--blue)"></i>未缓存输入</span>
          <span class="tk-key"><i style="background:var(--green)"></i>输出</span>
          <span class="tk-fhint">空列 = 无会话</span>
        </div>
        <div class="tk-bars" id="tk-bars" data-od-id="tkh-bars" bind:clientWidth={chartWidth}>
          <svg
            width={model.width}
            height={model.svgHeight}
            viewBox={`0 0 ${model.width} ${model.svgHeight}`}
            role="img"
            aria-label={`${isHour ? "24 小时" : RANGE_LABEL[range]}三段拆分柱图，${activeCount} / ${views.length} 有会话`}
          >
            {#each model.gridY as y (y)}
              <line class="grid" x1={model.tickX} x2={model.rightX} y1={y} y2={y} />
            {/each}
            {#each model.ticks as tick (`${tick.y}-${tick.text}`)}
              <text class="tick" x={model.tickX - 5} y={tick.y} text-anchor="end" font-size="11">{tick.text}</text>
            {/each}
            {#each model.bars as bar (bar.index)}
              <!-- svelte-ignore a11y_click_events_have_key_events -->
              <!-- svelte-ignore a11y_no_static_element_interactions -->
              <rect
                class="hit"
                class:sel={bar.selected}
                data-i={bar.index}
                x={bar.hitX}
                y={model.top}
                width={bar.hitW}
                height={model.hitHeight}
                fill="transparent"
                onclick={() => select(bar.index)}
              />
              {#if bar.empty && bar.emptyRect}
                <rect class="emptycol" x={bar.emptyRect.x} y={bar.emptyRect.y} width={bar.emptyRect.width} height={bar.emptyRect.height} rx="1.5" />
              {:else}
                {#each bar.segments as seg (seg.key)}
                  <rect x={seg.x} y={seg.y} width={seg.width} height={seg.height} fill={seg.fill} />
                {/each}
              {/if}
              {#if bar.showLabel}
                <text class="xlabel" class:on={bar.selected} x={bar.labelX} y={bar.labelY} text-anchor="middle" font-size="11">{bar.label}</text>
              {/if}
            {/each}
            <line class="base" x1={model.tickX} x2={model.rightX} y1={model.baseY} y2={model.baseY} />
          </svg>
        </div>
      </section>
      <section class="tk-card tk-selbar" id="tk-sel" data-od-id="tkh-sel" aria-live="polite" aria-label="已选分桶">
        {#if current}
          <div class="tk-selinfo">
            {#if current.usage}
              <span class="tk-seltitle">已选 {current.label} 桶 · {formatTokensShort(current.total)} tok · {formatCount(current.requests)} 请求</span>
              <span class="tk-selmeta">缓存读 {formatTokensShort(current.usage.cache_read)} · 未缓存 {formatTokensShort(current.usage.uncached_in)} · 输出 {formatTokensShort(current.usage.output)}</span>
            {:else}
              <span class="tk-seltitle">已选 {current.label} 桶 · 无会话（—）</span>
              <span class="tk-selmeta">空列 = 该{isHour ? "小时" : "天"}无会话，不补 0、不插值</span>
            {/if}
          </div>
          <button type="button" class="tk-navbtn" data-step="-1" aria-label="上一桶" title="上一桶（←）" onclick={() => stepBy(-1)}><svg class="ic" viewBox="0 0 16 16" aria-hidden="true"><path d="M9.8 3.4 5.2 8l4.6 4.6"/></svg></button>
          <button type="button" class="tk-navbtn" data-step="1" aria-label="下一桶" title="下一桶（→）" onclick={() => stepBy(1)}><svg class="ic" viewBox="0 0 16 16" aria-hidden="true"><path d="M6.2 3.4 10.8 8l-4.6 4.6"/></svg></button>
          <a class="tk-linkbtn" href={tokenHref(bucketState)} onclick={(event) => followToken(event, bucketState)} data-nav="bucket" data-rd-keep-theme>{current.usage ? "单桶详情" : "查看空桶"} <span aria-hidden="true">›</span></a>
        {:else}
          <div class="tk-selinfo"><span class="tk-seltitle">已选 — · 无可选分桶</span></div>
        {/if}
      </section>
      <section class="tk-card tk-sum" aria-label="三段合计" data-od-id="tkh-sum">
        <div class="tk-cell" data-od-id="tkh-cell-0"><span>缓存读</span><b id="tk-sum-cache">{formatTokensShort(totals.cache)}</b></div>
        <div class="tk-cell" data-od-id="tkh-cell-1"><span>未缓存输入</span><b id="tk-sum-uncached">{formatTokensShort(totals.uncached)}</b></div>
        <div class="tk-cell" data-od-id="tkh-cell-2"><span>输出</span><b id="tk-sum-output">{formatTokensShort(totals.output)}</b></div>
      </section>
      <p class="tk-note" id="tk-note" data-od-id="tkh-note">{note}</p>
    </div>
  {:else}
    <div class="tk-body">
      <section class="tk-card tk-empty" role="status">
        {#if error}
          <span class="tk-empty-title">明细读取失败</span>
          <span class="tk-empty-sub">{error}</span>
          <button type="button" class="tk-linkbtn" onclick={onRetry}>重试</button>
        {:else}
          <span class="tk-empty-title">{loading ? "加载三段明细…" : "明细不可用 · —"}</span>
        {/if}
      </section>
    </div>
  {/if}
</DetailFrame>

<style>
  .tk-empty .tk-linkbtn { margin-top: 4px; }
</style>
