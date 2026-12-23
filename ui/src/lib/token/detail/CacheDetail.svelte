<script lang="ts">
  import type { TokenCacheDetail, TokenRange } from "../types";
  import { RANGE_LABEL, sourceDisplay, usageTotal } from "../types";
  import { formatRate, formatShare, formatTokens, formatTokensShort } from "../format";
  import { trendLinkRange, type TokenNavState } from "../routes";
  import { followToken, navigateToken, tokenHref } from "../links";
  import DetailFrame from "./DetailFrame.svelte";
  import HitRateLine from "./HitRateLine.svelte";

  let {
    detail,
    loading,
    error,
    range,
    source,
    onRetry,
  }: {
    detail: TokenCacheDetail | null;
    loading: boolean;
    error: string | null;
    range: TokenRange;
    source: string;
    onRetry: () => void;
  } = $props();

  const back: TokenNavState = $derived({ view: "overview", range, source });
  const hourlyState: TokenNavState = $derived({ view: "hourly", range, source });
  const trendState: TokenNavState = $derived({ view: "trend", range: trendLinkRange(range), source });
  const distroState: TokenNavState = $derived({ view: "distro", range, source });
  const ctx = $derived(`${RANGE_LABEL[range]} · ${sourceDisplay(source)}`);

  const usage = $derived(detail?.usage ?? null);
  const rate = $derived(detail?.hit_rate ?? null);
  const previousRate = $derived(detail?.previous_hit_rate ?? null);
  const pointDelta = $derived(rate != null && previousRate != null ? (rate - previousRate) * 100 : null);
  const deltaText = $derived.by(() => {
    if (pointDelta == null) return "无同期数据";
    if (pointDelta === 0) return "持平 ";
    return `${pointDelta > 0 ? "↑ " : "↓ "}${Math.abs(pointDelta).toFixed(2)} pt`;
  });
  const ring = $derived.by(() => {
    const circ = 2 * Math.PI * 28;
    const clamped = rate == null ? 0 : Math.max(0, Math.min(1, rate));
    const dash = circ * clamped;
    return { dash: dash.toFixed(2), rest: (circ - dash).toFixed(2) };
  });
  const rows = $derived.by(() => {
    if (!detail) return [];
    const u = detail.usage;
    const input = u.cache_read + u.uncached_in;
    const shareOf = (part: number) => (input > 0 ? part / input : null);
    return [
      { key: "cache", label: "缓存读", color: "var(--purple-fill)", text: formatTokensShort(u.cache_read), raw: formatTokens(u.cache_read), share: shareOf(u.cache_read), link: true },
      { key: "uncached", label: "未缓存输入", color: "var(--blue)", text: formatTokensShort(u.uncached_in), raw: formatTokens(u.uncached_in), share: shareOf(u.uncached_in), link: true },
      { key: "output", label: "输出", color: "var(--green)", text: formatTokensShort(u.output), raw: formatTokens(u.output), share: null, link: true },
      {
        key: "ratio",
        label: "节省倍数",
        color: "var(--warning)",
        text: detail.saved_ratio == null ? "—" : `${detail.saved_ratio.toFixed(1)}×`,
        raw: "缓存读 ÷ 未缓存输入",
        share: null,
        link: false,
      },
    ];
  });
  const axisNote = $derived.by(() => {
    const series = detail?.series ?? [];
    const vals = series.filter((value): value is number => value != null);
    if (!vals.length) return `无有效桶 · ${series.length} 桶`;
    const lowest = Math.min(...vals);
    const highest = Math.max(...vals);
    if (highest - lowest < 0.0005) return `纵轴 ${formatRate(highest)} 持平`;
    return `纵轴 ${formatRate(lowest)} – ${formatRate(highest)}`;
  });

  function pickBucket(index: number): void {
    navigateToken({ view: "bucket", range, source, bucket: index, from: "cache" });
  }
</script>

<DetailFrame view="token/detail-cache" title="缓存命中" {ctx} {back}>
  {#snippet jumps()}
    <a class="tk-linkbtn" href={tokenHref(hourlyState)} onclick={(event) => followToken(event, hourlyState)} data-nav="hourly" data-rd-keep-theme data-od-id="tkc-jump-hourly">按小时三段 <span aria-hidden="true">›</span></a>
    <a class="tk-linkbtn" href={tokenHref(trendState)} onclick={(event) => followToken(event, trendState)} data-nav="trend-days" data-rd-keep-theme data-od-id="tkc-jump-trend">14 天趋势 <span aria-hidden="true">›</span></a>
    <a class="tk-linkbtn" href={tokenHref(distroState)} onclick={(event) => followToken(event, distroState)} data-nav="distro" data-rd-keep-theme data-od-id="tkc-jump-distro">分布 <span aria-hidden="true">›</span></a>
  {/snippet}

  {#if detail && usage}
    <div class="tk-body" data-od-id="tkc-body">
      <section class="tk-card tk-hero" id="tk-hero" aria-label="缓存命中率" data-od-id="tkc-hero">
        <svg class="tk-ring" width="62" height="62" viewBox="0 0 62 62" role="img" aria-label={`缓存命中率 ${formatRate(rate)}`}>
          <circle cx="31" cy="31" r="28" fill="none" stroke="var(--track)" stroke-width="6" />
          {#if rate != null && rate > 0}
            <circle
              cx="31"
              cy="31"
              r="28"
              fill="none"
              stroke="var(--purple-fill)"
              stroke-width="6"
              stroke-linecap="round"
              stroke-dasharray={`${ring.dash} ${ring.rest}`}
              transform="rotate(-90 31 31)"
            />
          {/if}
        </svg>
        <div class="tk-herotext">
          <span class="tk-rate">{formatRate(rate)}</span>
          <span class="tk-ratelabel">缓存命中率 · 输出不进分母</span>
        </div>
        <div class="tk-heroside">
          <span class="tk-cmp">上期 {formatRate(previousRate)}</span>
          <span class="tk-delta" class:up={pointDelta != null && pointDelta > 0} class:down={pointDelta != null && pointDelta < 0}>{deltaText}</span>
          <span class="tk-total">窗口合计 {formatTokensShort(usageTotal(usage))} tok</span>
        </div>
      </section>
      <section class="tk-card tk-split" id="tk-split" aria-label="用量拆解" data-od-id="tkc-split">
        {#each rows as row (row.key)}
          {#if row.link}
            <a
              class="tk-srow tk-srowlink"
              href={tokenHref(hourlyState)}
              onclick={(event) => followToken(event, hourlyState)}
              data-nav="hourly"
              data-rd-keep-theme
              title={`${row.label} · 查看三段明细`}
            >
              <i class="tk-dot" style={`background:${row.color}`}></i>
              <span class="tk-sname">{row.label}</span>
              <span class="tk-sbar">{#if row.share != null}<i style={`width:${(row.share * 100).toFixed(1)}%;background:${row.color}`}></i>{/if}</span>
              <span class="tk-sshare">{row.share == null ? "" : formatShare(row.share)}</span>
              <span class="tk-svalue" title={row.raw}>{row.text}</span>
              <svg class="tk-schev" viewBox="0 0 16 16" aria-hidden="true"><path d="m6.5 4 4 4-4 4" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"/></svg>
            </a>
          {:else}
            <div class="tk-srow">
              <i class="tk-dot" style={`background:${row.color}`}></i>
              <span class="tk-sname">{row.label}</span>
              <span class="tk-sbar"></span>
              <span class="tk-sshare"></span>
              <span class="tk-svalue" title={row.raw}>{row.text}</span>
            </div>
          {/if}
        {/each}
      </section>
      <HitRateLine series={detail.series} labels={detail.labels} {axisNote} onpick={pickBucket} />
      <section class="tk-card tk-sample" id="tk-sample" aria-label="对照与样本" data-od-id="tkc-sample">
        <div class="tk-sline">
          <span>对照</span><b>{detail.compare_label}</b><span class="tk-muted">· {detail.compare_note}</span>
        </div>
        <div class="tk-sline">
          <span>样本</span><b>{detail.valid_buckets} / {detail.total_buckets} 桶有效</b><span class="tk-muted">· 分母为 0 的桶显示「—」，不补 0</span>
        </div>
      </section>
    </div>
  {:else}
    <div class="tk-body">
      <section class="tk-card tk-empty" role="status">
        {#if error}
          <span class="tk-empty-title">明细读取失败</span>
          <span class="tk-empty-sub">{error}</span>
          <button type="button" class="tk-linkbtn" onclick={onRetry}>重试</button>
        {:else}
          <span class="tk-empty-title">{loading ? "加载缓存命中明细…" : "明细不可用 · —"}</span>
        {/if}
      </section>
    </div>
  {/if}
</DetailFrame>

<style>
  .tk-empty .tk-linkbtn { margin-top: 4px; }
</style>
