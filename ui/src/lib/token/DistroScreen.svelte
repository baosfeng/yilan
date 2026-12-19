<script lang="ts">
  import type { TokenDimension, TokenSnapshot } from "./types";
  import { DIMENSION_LABEL, RANGE_LABEL, costValue, usageTotal } from "./types";
  import { deltaText, formatCost, formatCount, formatShare, formatTokensShort } from "./format";
  import { distroColor } from "./charts/palette";
  import Segmented from "./Segmented.svelte";

  let {
    snapshot,
    dimension,
    onDimension,
  }: {
    snapshot: TokenSnapshot;
    dimension: TokenDimension;
    onDimension: (id: string) => void;
  } = $props();

  const total = $derived(usageTotal(snapshot.summary.usage));
  /// 空窗口：数字一律「—」，占比条与对比条留空，不画 0。
  const hasData = $derived(total > 0 || snapshot.summary.requests > 0);
  const rows = $derived(snapshot.distro);
  const maxShare = $derived(rows.reduce((max, row) => Math.max(max, row.share), 0.0001));
  const covered = $derived(rows.reduce((sum, row) => sum + row.share, 0));
  const rangeLabel = $derived(RANGE_LABEL[snapshot.range as keyof typeof RANGE_LABEL] ?? "今日");
  const dimensionLabel = $derived(DIMENSION_LABEL[dimension]);

  const previousTotal = $derived(usageTotal(snapshot.previous.usage));
  const totalDelta = $derived(deltaText(total, previousTotal));
  const maxCompare = $derived(Math.max(total, previousTotal, 1));
  /// 成本：币种跟定价表走（默认 USD）；整窗无定价 → 「—」。
  const currency = $derived(snapshot.cost_currency || "USD");
  const cost = $derived(costValue(snapshot.cost));
</script>

<div class="screen" data-screen="distro" data-testid="token-distro">
  <div class="distro card">
    <div class="dc-head">
      <span class="dc-title">分布 · {rangeLabel}</span>
      <Segmented
        options={[
          { id: "project", label: "项目" },
          { id: "model", label: "模型" },
          { id: "session", label: "会话" },
        ]}
        value={dimension}
        compact
        ariaLabel="切换排行维度：项目 / 模型 / 会话"
        onchange={onDimension}
      />
      <span class="dc-total">{hasData ? `${formatTokensShort(total)} tok` : "—"}</span>
    </div>

    <div class="sharebar" aria-hidden="true">
      {#each rows as row (row.key)}
        <i style:width={`${(row.share * 100).toFixed(3)}%`} style:background={distroColor(row.color_index)}></i>
      {/each}
      <i class="rest" style:width={`${Math.max(0, (1 - covered) * 100).toFixed(3)}%`}></i>
    </div>

    <div class="rows" data-testid="distro-rows">
      {#if rows.length === 0}
        <div class="rows-empty">无分布数据 · 显示「—」而不是 0</div>
      {:else}
        {#each rows as row (row.key)}
          <div class="row" title={`${row.label} · ${formatShare(row.share)}`}>
            <div class="row-main">
              <i class="dot" style:background={distroColor(row.color_index)}></i>
              <span class="name">{row.label}</span>
              <span class="tok">{formatTokensShort(usageTotal(row.usage))}</span>
              <span class="cost">{formatCost(row.cost, currency)}</span>
              <span class="share">{formatShare(row.share)}</span>
            </div>
            <div class="row-sub">
              <span class="meta">{formatCount(row.sessions)} 会话 · {formatCount(row.requests)} 请求</span>
              <span class="micro">
                <i
                  style:width={`${Math.max(2, (row.share / maxShare) * 100).toFixed(1)}%`}
                  style:background={distroColor(row.color_index)}
                ></i>
              </span>
            </div>
          </div>
        {/each}
      {/if}
    </div>

    <div class="summary">
      <div class="cell"><span>总 Token</span><b>{hasData ? formatTokensShort(total) : "—"}</b></div>
      <div class="cell"><span>缓存读</span><b>{hasData ? formatTokensShort(snapshot.summary.usage.cache_read) : "—"}</b></div>
      <div class="cell"><span>未缓存</span><b>{hasData ? formatTokensShort(snapshot.summary.usage.uncached_in) : "—"}</b></div>
      <div class="cell"><span>输出</span><b>{hasData ? formatTokensShort(snapshot.summary.usage.output) : "—"}</b></div>
      <div class="cell"><span>成本</span><b>{formatCost(cost, currency)}</b></div>
      <div class="cell"><span>请求数</span><b>{hasData ? formatCount(snapshot.summary.requests) : "—"}</b></div>
    </div>

    <p class="caveat">
      {#if hasData}
        占比分母 = 窗口内全部{dimensionLabel}合计{#if covered < 0.999}（Top 8 覆盖 {formatShare(covered)}，其余未列出）{/if}
      {:else}
        占比分母 = 窗口内全部{dimensionLabel}合计（当前窗口无数据，显示「—」）
      {/if}
    </p>
  </div>

  <div class="compare card" data-testid="compare-card">
    <div class="cmp-head">
      <span class="cmp-title">{rangeLabel} vs 上一周期</span>
      <span class="cmp-delta" class:up={totalDelta.tone === "up"} class:down={totalDelta.tone === "down"}>{totalDelta.text}</span>
    </div>
    <div class="cmp-row">
      <span class="cmp-label">本期</span>
      <span class="cmp-track"><i class="cmp-bar cur" style:width={hasData ? `${Math.max(1, (total / maxCompare) * 100).toFixed(1)}%` : "0%"}></i></span>
      <span class="cmp-value">{hasData ? formatTokensShort(total) : "—"}</span>
    </div>
    <div class="cmp-row">
      <span class="cmp-label">上期</span>
      <span class="cmp-track"><i class="cmp-bar prev" style:width={hasData && previousTotal > 0 ? `${Math.max(1, (previousTotal / maxCompare) * 100).toFixed(1)}%` : "0%"}></i></span>
      <span class="cmp-value">{hasData && previousTotal > 0 ? formatTokensShort(previousTotal) : "—"}</span>
    </div>
  </div>
</div>

<style>
  .screen {
    height: 100%;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .card {
    background: var(--card);
    border: 0.5px solid var(--hairline);
    border-radius: var(--r-card);
  }

  .distro {
    flex: 1 1 auto;
    min-height: 0;
    display: flex;
    flex-direction: column;
    padding: 6px 12px 5px;
  }

  .dc-head {
    flex: 0 0 auto;
    min-height: 24px;
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .dc-title {
    font-size: 12.5px;
    font-weight: 600;
    white-space: nowrap;
  }

  .dc-total {
    margin-left: auto;
    font-family: var(--font-num);
    font-size: 12px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    color: var(--ink-2);
    white-space: nowrap;
  }

  .sharebar {
    flex: 0 0 6px;
    display: flex;
    gap: 1px;
    margin-top: 3px;
    border-radius: 3px;
    overflow: hidden;
    background: var(--track);
  }

  .sharebar i { display: block; height: 100%; }
  .sharebar .rest { background: var(--track); }

  .rows {
    flex: 1 1 auto;
    min-height: 0;
    display: flex;
    flex-direction: column;
    margin-top: 3px;
    overflow-y: auto;
    scrollbar-width: none;
  }

  .rows::-webkit-scrollbar { display: none; }

  .rows-empty {
    flex: 1;
    display: flex;
    align-items: center;
    justify-content: center;
    font-size: 12px;
    color: var(--ink-3);
  }

  .row {
    flex: 1 0 auto;
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 1px;
    padding: 0 1px;
    border-top: 0.5px solid color-mix(in srgb, var(--hairline) 70%, transparent);
  }

  .row:first-child { border-top: 0; }

  .row-main {
    display: flex;
    align-items: baseline;
    gap: 6px;
    min-width: 0;
  }

  .dot {
    width: 6px;
    height: 6px;
    border-radius: 2px;
    flex: 0 0 auto;
    align-self: center;
  }

  .name {
    font-size: 12px;
    line-height: 1.15;
    color: var(--ink);
    flex: 1 1 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .tok {
    font-family: var(--font-num);
    font-size: 12.5px;
    line-height: 1.15;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    flex: 0 0 auto;
  }

  .share {
    font-size: 11.5px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
    flex: 0 0 46px;
    text-align: right;
  }

  .cost {
    font-size: 11.5px;
    color: var(--ink-2);
    font-variant-numeric: tabular-nums;
    flex: 0 0 58px;
    text-align: right;
  }

  .row-sub {
    display: flex;
    align-items: center;
    gap: 6px;
    padding-left: 12px;
  }

  .meta {
    font-size: 11px;
    line-height: 1.1;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
    flex: 0 0 auto;
  }

  .micro {
    flex: 1 1 auto;
    height: 3px;
    border-radius: 2px;
    background: var(--track);
    overflow: hidden;
    min-width: 24px;
  }

  .micro i {
    display: block;
    height: 100%;
    border-radius: 2px;
    opacity: 0.85;
  }

  .summary {
    flex: 0 0 auto;
    display: grid;
    grid-template-columns: repeat(6, 1fr);
    align-items: center;
    gap: 4px;
    margin-top: 5px;
    padding: 4px 8px;
    border-radius: 8px;
    background: var(--fill);
  }

  .cell {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }

  .cell span {
    font-size: 11px;
    line-height: 1.2;
    color: var(--ink-3);
    white-space: nowrap;
  }

  .cell b {
    font-family: var(--font-num);
    font-size: 12.5px;
    line-height: 1.2;
    font-weight: 620;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .caveat {
    flex: 0 0 auto;
    margin: 2px 0 0;
    font-size: 11px;
    line-height: 1.3;
    color: var(--ink-3);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .compare {
    flex: 0 0 auto;
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 3px;
    padding: 5px 12px 6px;
  }

  .cmp-head {
    display: flex;
    align-items: baseline;
    gap: 6px;
  }

  .cmp-title {
    font-size: 12px;
    line-height: 1.25;
    font-weight: 600;
    white-space: nowrap;
  }

  .cmp-delta {
    margin-left: auto;
    font-size: 11px;
    color: var(--ink-2);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .cmp-delta.up { color: var(--warning); }
  .cmp-delta.down { color: var(--success); }

  .cmp-row {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .cmp-label {
    flex: 0 0 28px;
    font-size: 11px;
    line-height: 1.1;
    color: var(--ink-3);
    white-space: nowrap;
  }

  .cmp-track {
    flex: 1 1 auto;
    height: 5px;
    border-radius: 3px;
    background: var(--track);
    overflow: hidden;
  }

  .cmp-bar {
    display: block;
    height: 100%;
    border-radius: 3px;
  }

  .cmp-bar.cur { background: var(--accent); }
  .cmp-bar.prev { background: var(--ink-3); opacity: 0.55; }

  .cmp-value {
    flex: 0 0 52px;
    text-align: right;
    font-size: 11.5px;
    line-height: 1.1;
    color: var(--ink-2);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
</style>
