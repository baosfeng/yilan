<script lang="ts">
  import { tick } from "svelte";
  import type { TokenDimension, TokenRange, TokenSnapshot } from "./types";
  import { RANGE_LABEL, costValue, sourceLabel, usageTotal } from "./types";
  import {
    deltaText,
    formatClock,
    formatCost,
    formatCount,
    formatShare,
    formatTokensShort,
  } from "./format";
  import { distroColor, distroRowViews, sourceChips, type StatusModel } from "./viewModel";
  import type { TokenNavState } from "./routes";
  import { followToken, tokenHref } from "./links";

  let {
    snapshot,
    range,
    source,
    dimension,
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
    onDimension,
  }: {
    snapshot: TokenSnapshot | null;
    range: TokenRange;
    source: string;
    dimension: TokenDimension;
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
    onDimension: (dimension: TokenDimension) => void;
  } = $props();

  const RANGES: { id: TokenRange; label: string }[] = [
    { id: "today", label: "今日" },
    { id: "days7", label: "近 7 天" },
    { id: "days30", label: "近 30 天" },
  ];
  const DIMS: { id: TokenDimension; label: string }[] = [
    { id: "project", label: "项目" },
    { id: "model", label: "模型" },
    { id: "session", label: "会话" },
  ];

  let expanded = $state<string | null>(null);
  let rowsEl: HTMLDivElement | undefined = $state();

  /// range / source / 维度切换：清空行展开态（原型 render 时 state.expanded = null）。
  $effect(() => {
    void range;
    void source;
    void dimension;
    expanded = null;
  });

  const currency = $derived(snapshot?.cost_currency || "USD");
  const summary = $derived(snapshot?.summary ?? null);
  const total = $derived(usageTotal(summary?.usage));
  const previousTotal = $derived(usageTotal(snapshot?.previous.usage));
  const requests = $derived(summary?.requests ?? 0);
  const hasData = $derived(total > 0 || requests > 0);
  const rows = $derived(snapshot?.distro ?? []);
  const covered = $derived(rows.reduce((sum, row) => sum + row.share, 0));
  const maxShare = $derived(rows.reduce((max, row) => Math.max(max, row.share), 0.0001));
  const rowViews = $derived(distroRowViews(rows, currency, maxShare, expanded));
  const totalDelta = $derived(deltaText(total, previousTotal));
  const maxCompare = $derived(Math.max(total, previousTotal, 1));
  const cost = $derived(formatCost(costValue(snapshot?.cost), currency));
  const chips = $derived(sourceChips(snapshot, source, false));
  const badgeLabel = $derived(
    source === "all" ? "全部来源" : (snapshot?.sources?.find((row) => row.source === source)?.label ?? sourceLabel(source)),
  );
  const sessions = $derived(snapshot ? `${formatCount(snapshot.summary.sessions)} 会话` : "— 会话");
  const leftText = $derived(warning ?? (refreshed ? status.refreshedDistro : status.distro));
  const leftTitle = $derived(warning ?? status.full);
  const rightText = $derived(`生成于 ${snapshot ? formatClock(snapshot.generated_ms) : "—"} · Asia/Shanghai`);
  const rangeLabel = $derived(RANGE_LABEL[range]);
  const dimensionLabel = $derived(DIMS.find((item) => item.id === dimension)?.label ?? "项目");
  const caveat = $derived(
    hasData
      ? `占比分母 = 窗口内全部${dimensionLabel}合计${covered < 0.999 ? `（Top 8 覆盖 ${formatShare(covered)}，其余未列出）` : ""}`
      : `占比分母 = 窗口内全部${dimensionLabel}合计（当前窗口无数据，显示「—」）`,
  );
  const overviewState: TokenNavState = $derived({ view: "overview", range, source });
  const cacheState: TokenNavState = $derived({ view: "cache", range, source });
  const hourlyState: TokenNavState = $derived({ view: "hourly", range, source });
  const trendState: TokenNavState = $derived({ view: "trend", range, source });

  function toggleRow(key: string): void {
    expanded = expanded === key ? null : key;
    if (expanded === null) return;
    void tick().then(() => {
      const active = rowsEl?.querySelector(".tk-dex");
      if (active) ensureVisible(active);
    });
  }

  /// 展开明细滚动到可见（原型 ensureVisible：明细底边露出，但不顶掉行头）。
  function ensureVisible(el: Element): void {
    const sc = el.closest(".tk-drows") as HTMLElement | null;
    if (!sc) return;
    const head = el.previousElementSibling;
    const er = el.getBoundingClientRect();
    const sr = sc.getBoundingClientRect();
    if (er.bottom <= sr.bottom - 2) return;
    let want = sc.scrollTop + (er.bottom - sr.bottom + 4);
    if (head) {
      const hr = head.getBoundingClientRect();
      const maxByHead = sc.scrollTop + Math.max(0, hr.top - sr.top);
      if (want > maxByHead) want = maxByHead;
    }
    sc.scrollTop = Math.max(sc.scrollTop, want);
  }
</script>

<div class="rd rd-token" data-view="token/distro" data-testid="token-distro" data-od-id="tkd-root">
  <div class="tk-view" data-od-id="tkd-view">
    <header class="tk-head" data-od-id="tkd-head">
      <h1 data-od-id="tkd-title">Token</h1>
      <span class="tk-sourcebadge" data-testid="token-source-badge" data-od-id="tkd-badge" title="数据源：DSH · Claude Code · Codex · OpenCode（本机会话事件流）">{badgeLabel}</span>
      <span class="tk-sess" id="tk-sess" data-od-id="tkd-sess">{sessions}</span>
      <div class="tk-headactions" data-od-id="tkd-headactions">
        <div class="tk-seg" role="tablist" aria-label="统计范围" id="tk-range" data-od-id="tkd-range">
          {#each RANGES as item (item.id)}
            <button
              type="button"
              role="tab"
              class:on={range === item.id}
              data-range={item.id}
              aria-selected={range === item.id}
              onclick={() => onRange(item.id)}
            >{item.label}</button>
          {/each}
        </div>
        <button
          type="button"
          class="tk-iconbtn"
          class:spinning={refreshing}
          id="tk-refresh"
          data-od-id="tkd-refresh"
          aria-label="刷新 Token 索引"
          title="刷新索引（增量）"
          aria-busy={refreshing}
          onclick={onRefresh}
        ><svg class="ic" viewBox="0 0 16 16" aria-hidden="true"><path d="M13 8a5 5 0 1 1-1.6-3.7M13 2.6V6h-3.4"/></svg></button>
      </div>
    </header>
    <div class="tk-switch" data-od-id="tkd-switch">
      <div class="tk-seg" role="tablist" aria-label="切换 Token 屏：总览 / 分布" id="tk-screen" data-od-id="tkd-screen">
        <a
          href={tokenHref(overviewState)}
          onclick={(event) => followToken(event, overviewState)}
          data-rd-keep-theme
          data-nav="back"
          role="tab"
          aria-selected="false"
          data-od-id="tkd-tab-overview"
        >总览</a>
        <button type="button" role="tab" class="on" aria-selected="true" data-od-id="tkd-tab-distro">分布</button>
      </div>
    </div>
    <div
      class="tk-sources"
      role="group"
      aria-label="按来源筛选：全部 / DSH / Claude Code / Codex / OpenCode / Gemini CLI / GitHub Copilot CLI / OpenClaw"
      id="tk-sources"
      data-od-id="tkd-sources"
    >
      {#each chips as chip (chip.id)}
        <button
          type="button"
          class="tk-schip"
          class:on={source === chip.id}
          data-source={chip.id}
          aria-pressed={source === chip.id}
          title={chip.title}
          onclick={() => onSource(chip.id)}
        >{chip.label}</button>
      {/each}
    </div>

    <div class="tk-dwrap" id="tk-dwrap" data-od-id="tkd-dwrap">
      {#if snapshot}
        <section class="tk-card tk-distro" aria-label="分布排行">
          <div class="tk-dchead">
            <span class="tk-dctitle">分布 · {rangeLabel}</span>
            <div class="tk-seg compact" role="tablist" aria-label="切换排行维度：项目 / 模型 / 会话" id="tk-dim">
              {#each DIMS as item (item.id)}
                <button
                  type="button"
                  role="tab"
                  data-dim={item.id}
                  class:on={dimension === item.id}
                  aria-selected={dimension === item.id}
                  onclick={() => onDimension(item.id)}
                >{item.label}</button>
              {/each}
            </div>
            <span class="tk-dctotal">{hasData ? `${formatTokensShort(total)} tok` : "—"}</span>
          </div>
          <div class="tk-sharebar" aria-hidden="true">
            {#each rows as row (`${row.key}-${row.color_index}`)}
              <i style={`width:${(row.share * 100).toFixed(3)}%;background:${distroColor(row.color_index)}`}></i>
            {/each}
            <i style={`width:${Math.max(0, (1 - covered) * 100).toFixed(3)}%;background:var(--track)`}></i>
          </div>
          <div class="tk-drows" id="tk-drows" bind:this={rowsEl} data-testid="distro-rows">
            {#if rowViews.length === 0}
              <div class="tk-dempty">无分布数据 · 显示「—」而不是 0</div>
            {:else}
              {#each rowViews as row (row.key)}
                <button
                  type="button"
                  class="tk-drow"
                  data-row={row.index}
                  data-row-key={row.key}
                  aria-expanded={row.expanded}
                  aria-controls={row.dexId}
                  title={`${row.label} · 点击展开明细`}
                  onclick={() => toggleRow(row.key)}
                >
                  <div class="tk-dmain">
                    <i class="tk-ddot" style={`background:${row.color}`}></i>
                    <span class="tk-dname">{row.label}</span>
                    <span class="tk-dtok">{row.total}</span>
                    <span class="tk-dcost">{row.cost}</span>
                    <span class="tk-dshare">{row.share}</span>
                    <svg class="tk-dchev" viewBox="0 0 16 16" aria-hidden="true"><path d="m6.5 4 4 4-4 4" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"/></svg>
                  </div>
                  <div class="tk-dsub">
                    <span class="tk-dmeta">{row.sessions} 会话 · {row.requests} 请求</span>
                    <span class="tk-dmicro"><i style={`width:${row.microWidth};background:${row.color}`}></i></span>
                  </div>
                </button>
                {#if row.expanded}
                  <div class="tk-dex" id={row.dexId}>
                    {#each row.parts as part (part.label)}
                      <div class="tk-dexrow">
                        <i class="tk-ddot" style={`background:${part.color}`}></i>
                        <span class="tk-dexname">{part.label}</span>
                        <span class="tk-dexbar"><i style={`width:${part.width};background:${part.color}`}></i></span>
                        <span class="tk-dexpct">{part.pct}</span>
                        <span class="tk-dexval">{part.value}</span>
                      </div>
                    {/each}
                    <div class="tk-dexmeta">
                      <span>会话 <b>{row.sessions}</b></span>
                      <span>请求 <b>{row.requests}</b></span>
                      <span>成本 <b>{row.cost}</b></span>
                      <span>占比 <b>{row.share}</b></span>
                    </div>
                    <div class="tk-dexlinks">
                      <a class="tk-linkbtn" href={tokenHref(cacheState)} onclick={(event) => followToken(event, cacheState)} data-nav="cache" data-rd-keep-theme>缓存命中 <span aria-hidden="true">›</span></a>
                      <a class="tk-linkbtn" href={tokenHref(hourlyState)} onclick={(event) => followToken(event, hourlyState)} data-nav="hourly" data-rd-keep-theme>按小时三段 <span aria-hidden="true">›</span></a>
                      <a class="tk-linkbtn" href={tokenHref(trendState)} onclick={(event) => followToken(event, trendState)} data-nav="trend" data-rd-keep-theme>14 天 <span aria-hidden="true">›</span></a>
                    </div>
                  </div>
                {/if}
              {/each}
            {/if}
          </div>
          <div class="tk-dsum">
            <div class="tk-dcell"><span>总 Token</span><b>{hasData ? formatTokensShort(total) : "—"}</b></div>
            <div class="tk-dcell"><span>缓存读</span><b>{hasData ? formatTokensShort(summary?.usage.cache_read ?? 0) : "—"}</b></div>
            <div class="tk-dcell"><span>未缓存</span><b>{hasData ? formatTokensShort(summary?.usage.uncached_in ?? 0) : "—"}</b></div>
            <div class="tk-dcell"><span>输出</span><b>{hasData ? formatTokensShort(summary?.usage.output ?? 0) : "—"}</b></div>
            <div class="tk-dcell"><span>成本</span><b>{cost}</b></div>
            <div class="tk-dcell"><span>请求数</span><b>{hasData ? formatCount(requests) : "—"}</b></div>
          </div>
          <p class="tk-dcaveat">{caveat}</p>
        </section>
        <section class="tk-card tk-compare" aria-label="与上一周期对比" data-testid="compare-card">
          <div class="tk-cmphead">
            <span class="tk-cmptitle">{rangeLabel} vs 上一周期</span>
            <span class="tk-cmpdelta" class:up={totalDelta.tone === "up"} class:down={totalDelta.tone === "down"}>{totalDelta.text}</span>
          </div>
          <div class="tk-cmprow">
            <span class="tk-cmplabel">本期</span>
            <span class="tk-cmptrack"><i class="tk-cmpbar cur" style={`width:${hasData ? `${Math.max(1, (total / maxCompare) * 100).toFixed(1)}%` : "0%"}`}></i></span>
            <span class="tk-cmpvalue">{hasData ? formatTokensShort(total) : "—"}</span>
          </div>
          <div class="tk-cmprow">
            <span class="tk-cmplabel">上期</span>
            <span class="tk-cmptrack"><i class="tk-cmpbar prev" style={`width:${hasData && previousTotal > 0 ? `${Math.max(1, (previousTotal / maxCompare) * 100).toFixed(1)}%` : "0%"}`}></i></span>
            <span class="tk-cmpvalue">{hasData && previousTotal > 0 ? formatTokensShort(previousTotal) : "—"}</span>
          </div>
        </section>
      {:else}
        <section class="tk-card tk-empty" role="status">
          {#if failure}
            <span class="tk-empty-title">Token 数据不可用</span>
            <span class="tk-empty-sub">{failure}</span>
            <button type="button" class="tk-linkbtn" onclick={onRetry}>重试</button>
          {:else}
            <span class="tk-empty-title">{loading ? "加载 Token 分布…" : "暂无 Token 分布数据 · —"}</span>
            <span class="tk-empty-sub">当前窗口或来源没有会话事件；占比与金额显示「—」，不补 0。</span>
          {/if}
        </section>
      {/if}
    </div>

    <footer class="tk-band" data-testid="token-status" title={leftTitle} data-od-id="tkd-band">
      <span class="tk-bandleft" id="tk-bandleft" data-od-id="tkd-bandleft">{leftText}</span>
      <span class="tk-bandright" id="tk-bandright" data-od-id="tkd-bandright">{rightText}</span>
    </footer>
  </div>
</div>

<style>
  .tk-iconbtn.spinning .ic { animation: tk-spin 0.7s linear infinite; }
  @keyframes tk-spin { to { transform: rotate(360deg); } }
  .tk-empty .tk-linkbtn { margin-top: 4px; }
</style>
