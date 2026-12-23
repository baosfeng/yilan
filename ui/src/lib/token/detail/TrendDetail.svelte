<script lang="ts">
  import { tick } from "svelte";
  import type { TokenRange, TokenSnapshot } from "../types";
  import { RANGE_LABEL, sourceDisplay, usageTotal } from "../types";
  import { formatCount, formatRate, formatTokensShort } from "../format";
  import { maxBucketTotal, seriesViews, stackedBarsModel } from "../viewModel";
  import type { TokenNavState } from "../routes";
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
  const unit = $derived(isHour ? "小时" : "天");
  const series = $derived(snapshot?.series ?? []);
  const views = $derived(seriesViews(series, range));
  const selected = $derived(views.length ? Math.min(Math.max(index, 0), views.length - 1) : 0);
  const current = $derived(views[selected] ?? null);
  const validCount = $derived(views.filter((view) => view.usage != null).length);
  const maxTotalRaw = $derived(maxBucketTotal(series));
  const title = $derived(isHour ? "时段趋势明细" : "天趋势明细");
  const ctitle = $derived(isHour ? "每小时用量" : "每日用量");
  const ctx = $derived(`${RANGE_LABEL[range]} · ${sourceDisplay(source)}`);
  const back: TokenNavState = $derived({ view: "overview", range, source });
  const hourlyState: TokenNavState = $derived({ view: "hourly", range, source, bucket: selected });
  const cacheState: TokenNavState = $derived({ view: "cache", range, source });
  const distroState: TokenNavState = $derived({ view: "distro", range, source });
  const bucketState: TokenNavState = $derived({ view: "bucket", range, source, bucket: selected, from: "trend" });

  let mode = $state<"chart" | "table">("chart");
  let chartWidth = $state(0);
  let tbodyEl: HTMLDivElement | undefined = $state();

  const model = $derived(
    stackedBarsModel({
      series,
      range,
      width: chartWidth,
      selected,
      plotHeight: 236,
      axisHeight: 27,
      top: 6,
      maxBarWidth: 14,
      labelOffset: 19,
    }),
  );

  $effect(() => {
    void mode;
    void selected;
    if (mode !== "table") return;
    void tick().then(revealSelectedRow);
  });

  function revealSelectedRow(): void {
    const tb = tbodyEl;
    if (!tb) return;
    const row = tb.querySelector(".tk-trow.sel") as HTMLElement | null;
    if (!row) return;
    const rr = row.getBoundingClientRect();
    const br = tb.getBoundingClientRect();
    if (rr.bottom > br.bottom) tb.scrollTop += rr.bottom - br.bottom + 1;
    else if (rr.top < br.top) tb.scrollTop -= br.top - rr.top + 1;
  }

  function select(next: number): void {
    if (next === selected) return;
    navigateToken({ view: "trend", range, source, day: next });
  }
  function stepBy(dir: number): void {
    if (!views.length) return;
    const next = (selected + dir + views.length) % views.length;
    navigateToken({ view: "trend", range, source, day: next });
  }
  function setMode(next: "chart" | "table"): void {
    if (next === mode) return;
    mode = next;
  }
</script>

<DetailFrame view="token/detail-trend" {title} {ctx} {back}>
  {#snippet jumps()}
    <a class="tk-linkbtn" href={tokenHref(hourlyState)} onclick={(event) => followToken(event, hourlyState)} data-nav="hourly" data-rd-keep-theme data-od-id="tkt-jump-hourly">按小时三段 <span aria-hidden="true">›</span></a>
    <a class="tk-linkbtn" href={tokenHref(cacheState)} onclick={(event) => followToken(event, cacheState)} data-nav="cache" data-rd-keep-theme data-od-id="tkt-jump-cache">缓存命中 <span aria-hidden="true">›</span></a>
    <a class="tk-linkbtn" href={tokenHref(distroState)} onclick={(event) => followToken(event, distroState)} data-nav="distro" data-rd-keep-theme data-od-id="tkt-jump-distro">分布 <span aria-hidden="true">›</span></a>
  {/snippet}

  {#if snapshot}
    <section class="tk-card tk-trendhead" id="tk-trend-head" data-od-id="tkt-trendhead" aria-label="趋势概览">
      <div class="tk-hrow">
        <span class="tk-ctitle">{isHour ? "今日 · 24 小时" : RANGE_LABEL[range]}</span>
        <span class="tk-csub">{validCount} / {views.length} {isHour ? "小时有会话" : "天有数据"}</span>
        <div class="tk-seg compact" role="tablist" aria-label="柱图 / 表格">
          <button type="button" role="tab" data-mode="chart" class:on={mode === "chart"} aria-selected={mode === "chart"} onclick={() => setMode("chart")}>柱图</button>
          <button type="button" role="tab" data-mode="table" class:on={mode === "table"} aria-selected={mode === "table"} onclick={() => setMode("table")}>表格</button>
        </div>
      </div>
      <div class="tk-kpis">
        <span>合计<b>{formatTokensShort(usageTotal(snapshot.totals.usage))}</b></span>
        <span>请求<b>{formatCount(snapshot.totals.requests)}</b></span>
        <span>命中率<b>{formatRate(snapshot.cache_hit_rate)}</b></span>
        <span class="tk-fhint">最多展示 33 天</span>
      </div>
    </section>
    <div class="tk-body" id="tk-body" data-od-id="tkt-body" class:fill={mode === "table"}>
      <div id="tk-chart-mode" class="tk-chartwrap tk-card" data-od-id="tkt-chartwrap" hidden={mode !== "chart"} bind:clientWidth={chartWidth}>
        <div class="tk-chead" data-od-id="tkt-chead">
          <span class="tk-ctitle" id="tk-ctitle">{ctitle}</span>
          <span class="tk-legend" style="margin-left:auto">
            <span class="tk-key"><i style="background:var(--purple-fill)"></i>缓存读</span>
            <span class="tk-key"><i style="background:var(--blue)"></i>未缓存</span>
            <span class="tk-key"><i style="background:var(--green)"></i>输出</span>
            <span class="tk-key"><i class="tk-empty-swatch"></i>无会话</span>
          </span>
        </div>
        <div class="tk-bars" id="tk-bars" data-od-id="tkt-bars">
          <svg
            width={model.width}
            height={model.svgHeight}
            viewBox={`0 0 ${model.width} ${model.svgHeight}`}
            role="img"
            aria-label={`${isHour ? "今日 24 小时" : RANGE_LABEL[range]}趋势柱图，${validCount} / ${views.length} 有会话`}
          >
            {#each model.gridY as y (y)}
              <line class="grid" x1={model.tickX} x2={model.rightX} y1={y} y2={y} />
            {/each}
            {#each model.ticks as tickData (`${tickData.y}-${tickData.text}`)}
              <text class="tick" x={model.tickX - 5} y={tickData.y} text-anchor="end" font-size="11">{tickData.text}</text>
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
      </div>
      <section class="tk-card tk-selbar" id="tk-sel" data-od-id="tkt-sel" aria-live="polite" aria-label="已选分桶">
        {#if current}
          <div class="tk-selinfo">
            {#if current.usage}
              <span class="tk-seltitle">已选 {current.label} · {formatTokensShort(current.total)} tok</span>
              <span class="tk-selmeta">{formatCount(current.requests)} 请求 · 命中 {formatRate(current.hit)} · 缓存读 {formatTokensShort(current.usage.cache_read)}</span>
            {:else}
              <span class="tk-seltitle">已选 {current.label} · 无会话（—）</span>
              <span class="tk-selmeta">该{unit}无数据：柱留空，不补 0、不插值</span>
            {/if}
          </div>
          <button type="button" class="tk-navbtn" data-step="-1" aria-label={`上一${unit}`} title={`上一${unit}（←）`} onclick={() => stepBy(-1)}><svg class="ic" viewBox="0 0 16 16" aria-hidden="true"><path d="M9.8 3.4 5.2 8l4.6 4.6"/></svg></button>
          <button type="button" class="tk-navbtn" data-step="1" aria-label={`下一${unit}`} title={`下一${unit}（→）`} onclick={() => stepBy(1)}><svg class="ic" viewBox="0 0 16 16" aria-hidden="true"><path d="M6.2 3.4 10.8 8l-4.6 4.6"/></svg></button>
          <a class="tk-linkbtn" href={tokenHref(bucketState)} onclick={(event) => followToken(event, bucketState)} data-nav="bucket" data-rd-keep-theme>单桶详情 <span aria-hidden="true">›</span></a>
        {:else}
          <div class="tk-selinfo"><span class="tk-seltitle">已选 — · 无可选分桶</span></div>
        {/if}
      </section>
      <section class="tk-card tk-trendcard" id="tk-table-mode" data-od-id="tkt-table" hidden={mode !== "table"} aria-label="趋势明细表">
        <div class="tk-trow thead">
          <span class="tk-cdate">{isHour ? "小时" : "日期"}</span>
          <span class="tk-cbar" style="background:none"></span>
          <span class="tk-ctotal">总量</span>
          <span class="tk-cnum">未缓存</span>
          <span class="tk-cnum">输出</span>
          <span class="tk-cnum">缓存读</span>
          <span class="tk-cnum">请求</span>
          <span class="tk-crate">命中率</span>
        </div>
        <div class="tk-tbody" id="tk-tbody" bind:this={tbodyEl}>
          {#each views as day (day.index)}
            {@const usage = day.usage}
            <button
              type="button"
              class="tk-trow"
              class:empty={usage == null}
              class:sel={day.index === selected}
              data-day={day.index}
              aria-pressed={day.index === selected}
              title={usage == null ? `${day.label} 无会话` : `${day.label} · ${formatCount(day.total)} tok`}
              onclick={() => select(day.index)}
            >
              <span class="tk-cdate">{day.label}</span>
              <span class="tk-cbar">{#if usage}<i style={`width:${Math.max(2, (day.total / maxTotalRaw) * 100).toFixed(1)}%`}></i>{/if}</span>
              <span class="tk-ctotal">{usage == null ? "—" : formatTokensShort(day.total)}</span>
              <span class="tk-cnum">{usage == null ? "—" : formatTokensShort(usage.uncached_in)}</span>
              <span class="tk-cnum">{usage == null ? "—" : formatTokensShort(usage.output)}</span>
              <span class="tk-cnum">{usage == null ? "—" : formatTokensShort(usage.cache_read)}</span>
              <span class="tk-cnum">{usage == null ? "—" : formatCount(day.requests)}</span>
              <span class="tk-crate">{formatRate(day.hit)}</span>
            </button>
          {/each}
        </div>
        <div class="tk-tfoot" id="tk-tfoot">
          {#if current?.usage}
            已选 <b>{current.label}</b> · <b>{formatCount(current.total)}</b> tok · <b>{formatCount(current.requests)}</b> 请求 · 命中率 <b>{formatRate(current.hit)}</b>
          {:else if current}
            已选 <b>{current.label}</b> · 该{unit}无会话（—）
          {/if}
        </div>
      </section>
    </div>
  {:else}
    <div class="tk-body" id="tk-body">
      <section class="tk-card tk-empty" role="status">
        {#if error}
          <span class="tk-empty-title">明细读取失败</span>
          <span class="tk-empty-sub">{error}</span>
          <button type="button" class="tk-linkbtn" onclick={onRetry}>重试</button>
        {:else}
          <span class="tk-empty-title">{loading ? "加载趋势明细…" : "明细不可用 · —"}</span>
        {/if}
      </section>
    </div>
  {/if}
</DetailFrame>

<style>
  .tk-empty .tk-linkbtn { margin-top: 4px; }
</style>
