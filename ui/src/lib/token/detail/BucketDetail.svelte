<script lang="ts">
  import type { TokenBucketDetail, TokenRange } from "../types";
  import { RANGE_LABEL, sourceDisplay, usageTotal } from "../types";
  import { formatClock, formatCount, formatShare, formatTokens, formatTokensShort } from "../format";
  import { backLabel, backNav, type BucketFrom, type TokenNavState } from "../routes";
  import { followToken, navigateToken, tokenHref } from "../links";
  import DetailFrame from "./DetailFrame.svelte";

  let {
    detail,
    loading,
    error,
    range,
    source,
    index,
    count,
    from,
    onRetry,
  }: {
    detail: TokenBucketDetail | null;
    loading: boolean;
    error: string | null;
    range: TokenRange;
    source: string;
    index: number;
    count: number;
    from: BucketFrom;
    onRetry: () => void;
  } = $props();

  const isHour = $derived(range === "today");
  const back: TokenNavState = $derived(backNav({ view: "bucket", range, source, bucket: index, from }, index));
  const backTitle = $derived(backLabel("bucket", from));
  const ctx = $derived(`${RANGE_LABEL[range]} · ${sourceDisplay(source)}`);
  const hourlyState: TokenNavState = $derived({ view: "hourly", range, source, bucket: index });
  const trendState: TokenNavState = $derived(isHour ? { view: "trend", range: "days7", source } : { view: "trend", range, source, day: index });
  const cacheState: TokenNavState = $derived({ view: "cache", range, source });

  const usage = $derived(detail?.usage ?? null);
  const hasUsage = $derived(detail != null && usage != null);
  const total = $derived(usageTotal(usage));
  const previousTotal = $derived(usageTotal(detail?.previous));
  const delta = $derived(detail?.usage && detail?.previous && previousTotal > 0 ? (total - previousTotal) / previousTotal : null);
  const deltaText = $derived.by(() => {
    if (delta == null) return "—";
    if (delta === 0) return "持平 ";
    return `${delta > 0 ? "↑ " : "↓ "}${Math.abs(delta * 100).toFixed(1)}%`;
  });
  const origin = $derived.by(() => {
    if (!detail) return "—";
    return isHour ? `${formatClock(detail.start_ms)} · UTC+8` : `${detail.bucket_label} · 全天`;
  });
  const emptyNote = $derived(
    isHour
      ? "这一桶没有会话落地，图上按空列处理；不补 0、不插值。"
      : "这一天没有会话落地，图上按空列处理；不补 0、不插值。",
  );
  const rows = $derived.by(() => {
    if (!detail || !usage) return [];
    const rowsBase = [
      { key: "cache", label: "缓存读", color: "var(--purple-fill)", value: usage.cache_read },
      { key: "uncached", label: "未缓存输入", color: "var(--blue)", value: usage.uncached_in },
      { key: "output", label: "输出", color: "var(--green)", value: usage.output },
      { key: "write", label: "缓存写", color: "var(--ink-3)", value: usage.cache_write },
    ];
    return rowsBase.map((row) => ({
      ...row,
      share: total > 0 ? row.value / total : null,
      raw: formatTokens(row.value),
      text: formatTokensShort(row.value),
    }));
  });
  const models = $derived(detail?.top_models ?? []);
  const maxShare = $derived(models.reduce((max, model) => Math.max(max, model.share), 0.0001));

  function step(dir: number): void {
    if (count <= 0) return;
    const next = (index + dir + count) % count;
    navigateToken({ view: "bucket", range, source, bucket: next, from });
  }
</script>

<DetailFrame view="token/detail-bucket" title="单桶详情" {ctx} {back} {backTitle}>
  {#snippet nav()}
    <span class="tk-nav tk-nav-fixed" data-od-id="tkb-nav">
      <button type="button" class="tk-navbtn" id="tk-prev" data-od-id="tkb-prev" aria-label="上一桶" title="上一桶（←）" disabled={count <= 1} onclick={() => step(-1)}><svg class="ic" viewBox="0 0 16 16" aria-hidden="true"><path d="M9.8 3.4 5.2 8l4.6 4.6"/></svg></button>
      <button type="button" class="tk-navbtn" id="tk-next" data-od-id="tkb-next" aria-label="下一桶" title="下一桶（→）" disabled={count <= 1} onclick={() => step(1)}><svg class="ic" viewBox="0 0 16 16" aria-hidden="true"><path d="M6.2 3.4 10.8 8l-4.6 4.6"/></svg></button>
    </span>
  {/snippet}
  {#snippet jumps()}
    <a class="tk-linkbtn" href={tokenHref(hourlyState)} onclick={(event) => followToken(event, hourlyState)} data-nav="hourly" data-rd-keep-theme data-od-id="tkb-jump-hourly">三段明细 <span aria-hidden="true">›</span></a>
    <a class="tk-linkbtn" href={tokenHref(trendState)} onclick={(event) => followToken(event, trendState)} data-nav="trend-days" data-rd-keep-theme data-od-id="tkb-jump-trend">14 天趋势 <span aria-hidden="true">›</span></a>
    <a class="tk-linkbtn" href={tokenHref(cacheState)} onclick={(event) => followToken(event, cacheState)} data-nav="cache" data-rd-keep-theme data-od-id="tkb-jump-cache">缓存命中 <span aria-hidden="true">›</span></a>
  {/snippet}

  <div class="tk-body" id="tk-body" data-od-id="tkb-body">
    {#if detail}
      <section class="tk-card tk-bhero" aria-label="单桶汇总">
        <div class="tk-bmain">
          <span class="tk-blabel">{detail.bucket_label} · 单桶明细</span>
          <span class="tk-btotal" class:missing={!hasUsage}>
            {#if hasUsage}{formatTokensShort(total)}<em>tok</em>{:else}—{/if}
          </span>
        </div>
        <div class="tk-bside">
          <span class="tk-breq">{formatCount(detail.requests)} 请求</span>
          <span class="tk-bprev">{detail.previous_label} {hasUsage ? formatTokensShort(previousTotal) : "—"}</span>
          <span class="tk-bdelta" class:up={delta != null && delta > 0} class:down={delta != null && delta < 0}>{deltaText}</span>
        </div>
      </section>
      {#if usage}
        <section class="tk-card tk-split" aria-label="四桶拆解">
          {#each rows as row (row.key)}
            <div class="tk-srow">
              <i class="tk-dot" style={`background:${row.color}`}></i>
              <span class="tk-sname">{row.label}</span>
              <span class="tk-sbar">{#if row.share != null}<i style={`width:${(row.share * 100).toFixed(1)}%;background:${row.color}`}></i>{/if}</span>
              <span class="tk-sshare">{row.share == null ? "—" : formatShare(row.share)}</span>
              <span class="tk-svalue" title={row.raw}>{row.text}</span>
            </div>
          {/each}
          <div class="tk-srow tk-meta">
            <span class="tk-sname">起始</span>
            <span class="tk-mvalue">{origin}</span>
            <span class="tk-svalue">{formatCount(detail.requests)} req</span>
          </div>
        </section>
        <section class="tk-card tk-models" aria-label="Top 模型">
          <div class="tk-mhead"><span class="tk-mtitle">Top 模型</span><span class="tk-msub">按本桶四桶合计</span></div>
          {#if models.length === 0}
            <div class="tk-empty"><span class="tk-empty-sub">无 Top 模型数据 · —</span></div>
          {:else}
            {#each models as model, i (`${model.label}-${i}`)}
              <div class="tk-model">
                <div class="tk-mrow">
                  <span class="tk-mname" title={model.label}>{model.label}</span>
                  <span class="tk-mshare">{formatShare(model.share)}</span>
                  <span class="tk-mval">{formatTokensShort(usageTotal(model.usage))}</span>
                </div>
                <span class="tk-mbar"><i style={`width:${Math.max(3, (model.share / maxShare) * 100).toFixed(1)}%`}></i></span>
              </div>
            {/each}
          {/if}
        </section>
        <p class="tk-note">单桶 = 该小时 / 该天窗口内的事件合计；provider 只在悬停文案里给出。</p>
      {:else}
        <section class="tk-card tk-empty" role="status">
          <span class="tk-empty-title">该桶无数据（—）</span>
          <span class="tk-empty-sub">{emptyNote}</span>
        </section>
        <p class="tk-note">单桶 = 该小时 / 该天窗口内的事件合计；provider 只在悬停文案里给出。</p>
      {/if}
    {:else}
      <section class="tk-card tk-empty" role="status">
        {#if error}
          <span class="tk-empty-title">明细读取失败</span>
          <span class="tk-empty-sub">{error}</span>
          <button type="button" class="tk-linkbtn" onclick={onRetry}>重试</button>
        {:else}
          <span class="tk-empty-title">{loading ? "加载单桶明细…" : "明细不可用 · —"}</span>
        {/if}
      </section>
    {/if}
  </div>
</DetailFrame>

<style>
  .tk-empty .tk-linkbtn { margin-top: 4px; }
</style>
