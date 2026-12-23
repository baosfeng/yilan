<script lang="ts">
  /// 展开态（原型 panel--billing-expanded）：全部窗口 + 用量（仅 supports_usage）。
  import type { InstanceView } from "./types";
  import { formatAmount, formatCount, formatQuotaPercent, formatTokensShort, resetLine, windowUsageText } from "./format";
  import { paceForWindow, paceLabel, paceTitle } from "./pace";
  import UsageChart from "./UsageChart.svelte";
  import { usageAxis } from "./usage";

  let {
    instance,
    onrange,
    nowMs = Date.now(),
    anchors = null,
  }: {
    instance: InstanceView;
    onrange: (range: string) => void;
    nowMs?: number;
    /** 原型 panel--billing-expanded 的锚点前缀（bx-*）；其他视图传 null。 */
    anchors?: "ollama" | null;
  } = $props();

  const balance = $derived(instance.balance);
  const usage = $derived(instance.usage);
  const windows = $derived(balance?.windows ?? []);
  const ranges = $derived(instance.supported_ranges.length > 0 ? instance.supported_ranges : ["24h", "7d", "30d"]);
  const axis = $derived(usage ? usageAxis(usage) : { from: "—", to: "—" });
  const groups = $derived((usage?.groups ?? []).slice(0, 3));
  const currency = $derived(balance?.currency ?? "USD");
  const bx = $derived(anchors === "ollama");

  function wrowAnchor(index: number): string | undefined {
    return bx && index < 3 ? `bx-wrow-${index + 1}` : undefined;
  }
  function modelAnchor(index: number): string | undefined {
    return bx && index < 3 ? `bx-model-${index + 1}` : undefined;
  }
</script>

<div class="ph-b-exp" data-od-id={bx ? "bx-exp" : undefined}>
  {#if balance}
    <section class="ph-b-block" aria-label="全部窗口" data-od-id={bx ? "bx-block-windows" : undefined}>
      <div class="ph-b-shead">
        <span>全部窗口</span><span class="ph-b-shead-sp"></span>
        <span class="note">{windows.length} 个 · 均为剩余比例</span>
      </div>
      {#each windows as item, index (item.id)}
        {@const wp = paceForWindow(item, nowMs)}
        <div class="ph-b-wrow" data-level={item.level} data-testid="window-row" data-od-id={wrowAnchor(index)}>
          <span class="ph-b-wname" title={item.title}>{item.title}</span>
          <span class="ph-b-wval">{formatQuotaPercent(item.remaining)}</span>
          <span class="ph-b-wusage">{windowUsageText(item) || "—"}</span>
          <span class="ph-b-wreset">
            {#if wp}<span class="ph-b-wpace" class:ahead={wp.state === "ahead"} title={paceTitle(wp)}>{paceLabel(wp)}</span> · {/if}
            {#if item.badge}<b class="ph-b-wbadge">{item.badge}</b>{/if}{resetLine(item.resets_at_ms, nowMs)}
          </span>
        </div>
      {/each}
      <div class="ph-b-legend" data-testid="pace-legend">竖线 = 均匀消耗线（按窗口已过时间）· ↑ 超前 = 消耗快于均匀节奏 · ↓ 落后</div>
    </section>
  {/if}

  {#if instance.supports_usage && usage}
    <section class="ph-b-block" aria-label="用量" data-od-id={bx ? "bx-block-usage" : undefined}>
      <div class="ph-b-shead">
        <span>用量</span>
        <span class="ph-b-shead-sp"></span>
        <div class="ph-seg" role="group" aria-label="用量范围" data-od-id={bx ? "bx-usage-range" : undefined}>
          {#each ranges as item (item)}
            <button type="button" aria-pressed={instance.range === item} class:on={instance.range === item} onclick={() => onrange(item)}>{item}</button>
          {/each}
        </div>
      </div>
      <div class="ph-b-metrics" data-od-id={bx ? "bx-metrics" : undefined}>
        <div class="ph-b-mline">
          <span class="k">请求</span><b data-od-id={bx ? "bx-u-req" : undefined}>{formatCount(usage.totals.request_count)}</b><span class="k">次</span>
          <span class="sep">·</span><span class="k">花费</span><b data-od-id={bx ? "bx-u-cost" : undefined}>{formatAmount(usage.totals.usage_usd, currency)}</b>
        </div>
        <div class="ph-b-mline">
          <span class="k">输入</span><span class="m">{formatTokensShort(usage.totals.input_tokens)}</span><span class="sep">·</span>
          <span class="k">缓存</span><span class="m">{formatTokensShort(usage.totals.cached_input_tokens)}</span><span class="sep">·</span>
          <span class="k">输出</span><span class="m">{formatTokensShort(usage.totals.output_tokens)}</span>
        </div>
      </div>
      <UsageChart {usage} chartAnchorId={bx ? "bx-chart" : undefined} readoutAnchorId={bx ? "bx-readout" : undefined} />
      <div class="ph-b-axis"><span>{axis.from}</span><span>{axis.to}</span></div>
      <div class="ph-b-divider"></div>
      <div class="ph-b-shead"><span>按模型</span><span class="ph-b-shead-sp"></span><span class="note">Top {groups.length}</span></div>
      {#each groups as group, index (group.id)}
        <div class="ph-b-mrow" data-od-id={modelAnchor(index)}>
          <span class="ph-b-mname" title={group.label}>{group.label}</span>
          <span class="ph-b-mreq">{formatCount(group.request_count)} 次</span>
          <span class="ph-b-mamt">{formatAmount(group.usage_usd, currency)}</span>
        </div>
      {:else}
        <div class="ph-b-nousage">暂无模型分组数据</div>
      {/each}
    </section>
  {:else if instance.supports_usage === false && instance.balance}
    <div class="ph-b-nousage">该来源只提供额度百分比，没有用量明细</div>
  {/if}
</div>
