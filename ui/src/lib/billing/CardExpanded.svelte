<script lang="ts">
  /// 展开态：全部窗口（含不可得）+ 余额明细 + 用量（仅 supports_usage）。
  import type { InstanceView } from "./types";
  import { formatAmount, formatClock, formatCount, formatQuotaPercent, formatResetAt, formatTokensShort, resetLine, windowUsageText } from "./format";
  import { paceForWindow, paceShort, paceTitle } from "./pace";
  import UsageChart from "./UsageChart.svelte";

  let { instance, onrange, nowMs = Date.now() }: { instance: InstanceView; onrange: (range: string) => void; nowMs?: number } = $props();

  const balance = $derived(instance.balance);
  const usage = $derived(instance.usage);
  const ranges = $derived(instance.supported_ranges.length > 0 ? instance.supported_ranges : ["24h", "7d", "30d"]);
  const axis = $derived.by(() => {
    if (!usage) return { from: "", to: "" };
    const day = usage.granularity === "day";
    const fmt = (ms: number) => {
      const d = new Date(ms);
      if (!day) return formatClock(ms);
      return `${d.getMonth() + 1}/${d.getDate()}`;
    };
    return { from: fmt(usage.from_ms), to: fmt(usage.until_ms) };
  });
  const groups = $derived((usage?.groups ?? []).slice(0, 3));
  /// 收起态已经能看到全部窗口时不重复列一遍，只给一行余额明细（面板高度预算 215–295pt）。
  const hiddenWindows = $derived((balance?.windows ?? []).slice(3));
  const detailLine = $derived.by(() => {
    if (!balance) return "";
    const parts: string[] = [];
    if (balance.included) {
      parts.push(`内含 ${formatAmount(balance.included.remaining, balance.currency)} / ${formatAmount(balance.included.allowance, balance.currency)}`);
      if (balance.included.period) parts.push(`${formatResetAt(balance.included.period.end_ms)} 重置`);
    }
    if (balance.purchased != null) parts.push(`已购 ${formatAmount(balance.purchased, balance.currency)}`);
    if (parts.length === 0 && balance.windows.length > 0) {
      const last = balance.windows[balance.windows.length - 1];
      parts.push(resetLine(last.resets_at_ms));
    }
    return parts.join(" · ");
  });
</script>

<div class="expanded" data-testid="card-expanded">
  {#if balance && hiddenWindows.length > 0}
    <section class="block">
      <div class="shead">
        <span>全部窗口</span>
        <span class="sp"></span>
        <span class="note">{balance.windows.length} 个 · 收起态只显示前 3 个</span>
      </div>
      {#each balance.windows as item (item.id)}
        {@const wp = paceForWindow(item, nowMs)}
        <div class="wrow" data-testid="window-row" data-level={item.level}>
          <span class="wname" title={item.title}>{item.title}</span>
          <span class="wval">{formatQuotaPercent(item.remaining)}</span>
          <span class="wusage">{windowUsageText(item) || (item.remaining == null ? "数据不可得" : "")}</span>
          <span class="wreset">
            {#if wp}<span class="wpace" data-state={wp.state} title={paceTitle(wp)}>{paceShort(wp)}</span> · {/if}
            {#if item.badge}<b class="wbadge">{item.badge}</b>{/if}
            {resetLine(item.resets_at_ms)}
          </span>
        </div>
      {/each}
      <div class="legend" data-testid="pace-legend">竖线 = 均匀消耗线（按窗口已过时间）· ↑ 超前 = 消耗快于均匀节奏 · ↓ 落后</div>
    </section>
  {:else if detailLine}
    <div class="detail" data-testid="balance-detail">{detailLine}</div>
  {/if}

  {#if instance.supports_usage && usage}
    <section class="block" data-testid="usage-block">
      <div class="shead">
        <span>用量</span>
        <span class="sp"></span>
        <div class="ranges" role="group" aria-label="用量范围">
          {#each ranges as item (item)}
            <button type="button" aria-pressed={instance.range === item} class:active={instance.range === item} onclick={() => onrange(item)}>{item}</button>
          {/each}
        </div>
      </div>
      <div class="metrics">
        <div class="mline"><span class="k">请求</span><b>{formatCount(usage.totals.request_count)}</b><span class="k">次</span><span class="sep">·</span><span class="k">花费</span><b>{formatAmount(usage.totals.usage_usd, balance?.currency ?? "USD")}</b></div>
        <div class="mline"><span class="k">输入</span><span class="m">{formatTokensShort(usage.totals.input_tokens)}</span><span class="sep">·</span><span class="k">缓存</span><span class="m">{formatTokensShort(usage.totals.cached_input_tokens)}</span><span class="sep">·</span><span class="k">输出</span><span class="m">{formatTokensShort(usage.totals.output_tokens)}</span></div>
      </div>
      <UsageChart buckets={usage.buckets} />
      <div class="axis"><span>{axis.from}</span><span>{axis.to}</span></div>
      <div class="divider"></div>
      <div class="shead"><span>按模型</span><span class="sp"></span><span class="note">Top {groups.length}</span></div>
      {#each groups as group (group.id)}
        <div class="mrow">
          <span class="mname" title={group.label}>{group.label}</span>
          <span class="mreq">{formatCount(group.request_count)} 次</span>
          <span class="mamt">{formatAmount(group.usage_usd, balance?.currency ?? "USD")}</span>
        </div>
      {/each}
    </section>
  {:else if instance.supports_usage === false && instance.balance}
    <div class="nousage">该来源只提供额度百分比，没有用量明细</div>
  {/if}
</div>

<style>
  .expanded {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding-top: 4px;
    border-top: 0.5px dashed var(--hairline);
  }

  .block {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .detail {
    font-size: 11.5px;
    line-height: 1.4;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .shead {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 11.5px;
    font-weight: 600;
    color: var(--ink-3);
    letter-spacing: 0.02em;
    min-height: 16px;
  }

  .sp { flex: 1; }

  .note {
    font-size: 11px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .wrow {
    display: grid;
    grid-template-columns: 70px 44px minmax(0, 1fr) auto;
    align-items: baseline;
    gap: 6px;
    min-height: 15px;
    font-size: 11px;
    line-height: 1.3;
    color: var(--ink-2);
  }

  .wname {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--ink-2);
  }

  .wval {
    font-family: var(--font-num);
    font-size: 11.5px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    color: var(--ink);
    text-align: right;
  }

  .wrow[data-level="danger"] .wval { color: var(--danger); }
  .wrow[data-level="warn"] .wval { color: var(--warning); }
  .wrow[data-level="unavailable"] .wval { color: var(--ink-3); }

  .wusage {
    font-size: 11px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .wreset {
    font-size: 11px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .wbadge {
    color: var(--danger);
    font-weight: 600;
    margin-right: 3px;
  }

  .wpace {
    font-variant-numeric: tabular-nums;
    color: var(--ink-3);
    font-weight: 600;
  }

  .wpace[data-state="ahead"] { color: var(--warning); }

  .legend {
    font-size: 11px;
    line-height: 1.4;
    color: var(--ink-3);
    padding-top: 1px;
  }

  .ranges {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    padding: 2px;
    border-radius: 7px;
    background: var(--fill);
  }

  .ranges button {
    appearance: none;
    border: 0;
    background: transparent;
    color: var(--ink-2);
    font: inherit;
    font-size: 11.5px;
    line-height: 1;
    height: 20px;
    padding: 0 8px;
    border-radius: 5px;
    cursor: pointer;
    font-variant-numeric: tabular-nums;
  }

  .ranges button.active {
    background: var(--seg-active);
    color: var(--ink);
    font-weight: 650;
    box-shadow: var(--control-highlight);
  }

  .ranges button:focus-visible {
    outline: 2px solid color-mix(in srgb, var(--accent) 55%, transparent);
    outline-offset: 1px;
  }

  .metrics {
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 11.5px;
    line-height: 1.35;
    color: var(--ink-2);
  }

  .mline {
    display: flex;
    align-items: baseline;
    gap: 4px;
    min-width: 0;
  }

  .mline .k { color: var(--ink-3); }

  .mline b, .mline .m {
    font-family: var(--font-num);
    font-size: 12.5px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    color: var(--ink);
  }

  .mline .m { color: var(--ink-2); }
  .sep { color: var(--ink-3); opacity: 0.6; padding: 0 2px; }

  .axis {
    display: flex;
    justify-content: space-between;
    font-family: var(--font-mono);
    font-size: 11px;
    color: var(--ink-3);
    margin-top: -1px;
  }

  .divider { height: 0.5px; background: var(--hairline); margin: 2px 0; }

  .mrow {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 20px;
  }

  .mname {
    font-family: var(--font-mono);
    font-size: 11.5px;
    color: var(--ink-2);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
    flex: 1;
  }

  .mreq {
    font-size: 11px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }

  .mamt {
    font-family: var(--font-num);
    font-size: 11.5px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    min-width: 60px;
    text-align: right;
  }

  .nousage {
    font-size: 11.5px;
    color: var(--ink-3);
  }
</style>
