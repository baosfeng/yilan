<script lang="ts">
  /// 实例卡：收起 / 展开 / 未配置 / 失败四态（正常 / 偏低 / 用尽由 level 派生）。
  import type { InstanceView, WindowView } from "./types";
  import { cardTone, collapsedWindows, isExpandable } from "./types";
  import { daysUntil, formatAmount, formatClock, resetLine, usageSummary } from "./format";
  import Icon from "./Icon.svelte";
  import QuotaCell from "./QuotaCell.svelte";
  import CardExpanded from "./CardExpanded.svelte";

  let {
    instance,
    expanded = false,
    ontoggle,
    onretry,
    onrange,
    oncredential,
    nowMs = Date.now(),
  }: {
    instance: InstanceView;
    expanded?: boolean;
    ontoggle: () => void;
    onretry: () => void;
    onrange: (range: string) => void;
    oncredential: () => void;
    /// 均匀消耗线的“现在”（用快照 generated_ms，保证同一屏一致）。
    nowMs?: number;
  } = $props();

  const tone = $derived(cardTone(instance));
  const expandable = $derived(isExpandable(instance));
  const cells = $derived(collapsedWindows(instance));
  /// 三列时角标独占一行、重置行下移（契约）；没有任何角标时不留空行，避免白占 11pt。
  const compact = $derived(cells.length >= 3 && cells.some((item) => !!item.badge));
  const balance = $derived(instance.balance);
  const stamp = $derived(
    instance.last_success_ms != null ? formatClock(instance.last_success_ms) : instance.state === "unconfigured" ? "未配置" : "—",
  );
  const needsCredential = $derived(
    instance.error_kind === "unauthorized" || instance.error_kind === "forbidden",
  );
  const heroText = $derived.by(() => {
    if (!balance) return "—";
    const value = balance.included?.remaining ?? balance.purchased;
    return formatAmount(value, balance.currency);
  });
  const heroLabel = $derived(balance?.included ? "内含额度" : "账户余额");
  const heroSub = $derived.by(() => {
    if (!balance) return "—";
    if (balance.included) {
      const days = daysUntil(balance.included.period?.end_ms);
      return `${days == null ? "本周期" : `本周期剩余 ${days} 天`} · ${resetLine(balance.included.period?.end_ms)}`;
    }
    return "余额型 · 无周期窗口";
  });
  const summary = $derived(
    instance.supports_usage && instance.usage ? usageSummary(instance.usage.totals) : "",
  );
  /// 失败且没有旧数据：用「—」额度格占位，不隐藏整块、也不伪装成 0。
  const placeholderWindow: WindowView = {
    id: "placeholder",
    title: "额度",
    remaining: null,
    used: null,
    limit: null,
    unit: null,
    resets_at_ms: null,
    window_kind: null,
    duration_secs: null,
    cycle_id: null,
    badge: null,
    level: "unavailable",
  };
</script>

<article
  class="card"
  class:expanded
  data-testid="billing-card"
  data-instance={instance.id}
  data-state={instance.state}
  data-tone={tone}
>
  <button
    type="button"
    class="head"
    disabled={!expandable}
    aria-expanded={expandable ? expanded : undefined}
    onclick={ontoggle}
    data-testid="card-head"
  >
    <span class="sym"><Icon name={instance.symbol} size={13} /></span>
    <span class="name" title={`${instance.title} · ${instance.id}`}>{instance.title}</span>
    {#if instance.state === "stale"}<span class="tag">旧数据</span>{/if}
    <span class="dot"></span>
    <span class="stamp">{stamp}</span>
    {#if expandable}
      <span class="chev"><Icon name={expanded ? "chevron-up" : "chevron-down"} size={11} /></span>
    {:else}
      <span class="chev ghost"></span>
    {/if}
  </button>

  {#if instance.state === "unconfigured"}
    <div class="setup">
      <span>配置凭据后查看额度</span>
      <button type="button" class="link" onclick={oncredential}>去配置</button>
    </div>
  {:else if instance.error_text}
    <div class="err" data-testid="card-error">
      <Icon name="warning" size={12} />
      <span class="err-text">{instance.error_text}</span>
      {#if needsCredential}
        <button type="button" class="retry" onclick={oncredential}>更新凭据</button>
      {:else}
        <button type="button" class="retry" onclick={onretry}>重试</button>
      {/if}
    </div>
  {/if}

  {#if balance}
    {#if cells.length > 0}
      <div class="cells" style={`--cols:${cells.length}`}>
        {#each cells as item (item.id)}
          <QuotaCell window={item} {compact} {nowMs} />
        {/each}
      </div>
    {:else}
      <div class="hero">
        <b class="hero-num">{heroText}</b>
        <span class="hero-label">{heroLabel}</span>
        {#if balance.currency !== "USD"}<span class="cur">{balance.currency}</span>{/if}
      </div>
      <div class="hero-sub">{heroSub}</div>
    {/if}
    {#if summary}
      <div class="summary" data-testid="usage-summary">{summary}</div>
    {/if}
  {:else if instance.state === "error"}
    <div class="missing">
      <QuotaCell window={placeholderWindow} compact={false} note="查询失败" />
    </div>
  {/if}

  {#if expanded && expandable}
    <CardExpanded {instance} {onrange} {nowMs} />
  {/if}
</article>

<style>
  .card {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 8px 9px 9px;
    border-radius: 9px;
    background: var(--card);
    border: 1px solid var(--line);
    box-shadow: 0 1px 2px color-mix(in srgb, var(--ink) 5%, transparent);
    min-width: 0;
  }

  .card.expanded {
    border-color: color-mix(in srgb, var(--blue) 26%, var(--line));
  }

  .head {
    appearance: none;
    border: 0;
    background: transparent;
    padding: 0;
    margin: 0;
    height: 22px;
    display: flex;
    align-items: center;
    gap: 5px;
    font: inherit;
    color: var(--ink);
    text-align: left;
    cursor: pointer;
    min-width: 0;
  }

  .head:disabled { cursor: default; }

  .head:focus-visible {
    outline: 2px solid color-mix(in srgb, var(--blue) 55%, transparent);
    outline-offset: 2px;
    border-radius: 4px;
  }

  .sym {
    display: inline-flex;
    color: var(--ink-2);
  }

  [data-tone="danger"] .sym, [data-tone="exhausted"] .sym { color: var(--red); }
  [data-tone="warn"] .sym { color: var(--amber); }

  .name {
    font-size: 11px;
    font-weight: 650;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
  }

  .tag {
    font-size: 8px;
    padding: 0 4px;
    border-radius: 3px;
    background: color-mix(in srgb, var(--amber) 16%, transparent);
    color: color-mix(in srgb, var(--amber) 78%, var(--ink));
    white-space: nowrap;
    line-height: 1.4;
  }

  .dot {
    width: 5px;
    height: 5px;
    border-radius: 50%;
    margin-left: auto;
    background: var(--ink-3);
    flex: 0 0 auto;
  }

  [data-state="error"] .dot, [data-state="stale"] .dot { background: var(--red); }
  [data-tone="normal"] .dot { background: var(--green); }
  [data-tone="warn"] .dot { background: var(--amber); }
  [data-tone="danger"] .dot, [data-tone="exhausted"] .dot { background: var(--red); }

  .stamp {
    font-family: ui-monospace, "SF Mono", Menlo, monospace;
    font-size: 8.5px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .chev {
    display: inline-flex;
    color: var(--ink-3);
    width: 11px;
  }

  .chev.ghost { width: 11px; }

  .cells {
    display: grid;
    grid-template-columns: repeat(var(--cols, 1), minmax(0, 1fr));
    gap: 8px;
    min-width: 0;
  }

  .hero {
    display: flex;
    align-items: baseline;
    gap: 5px;
    min-width: 0;
  }

  .hero-num {
    font-family: ui-monospace, "SF Mono", Menlo, monospace;
    font-size: 19px;
    font-weight: 650;
    letter-spacing: -0.02em;
    font-variant-numeric: tabular-nums;
    line-height: 1.15;
  }

  .hero-label {
    font-size: 9.5px;
    color: var(--ink-3);
  }

  .cur {
    font-size: 8.5px;
    color: var(--ink-3);
    margin-left: auto;
  }

  .hero-sub {
    font-size: 8.5px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .summary {
    font-size: 8.5px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .setup {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 9.5px;
    color: var(--ink-2);
  }

  .link {
    appearance: none;
    border: 0;
    background: transparent;
    color: var(--blue);
    font: inherit;
    font-size: 9.5px;
    font-weight: 600;
    cursor: pointer;
    padding: 0;
  }

  .err {
    display: flex;
    align-items: flex-start;
    gap: 5px;
    padding: 3px 6px;
    border-radius: 6px;
    background: color-mix(in srgb, var(--red) 8%, transparent);
    color: var(--red);
    min-width: 0;
  }

  .err :global(svg) { margin-top: 1px; }

  .err-text {
    flex: 1;
    font-size: 9px;
    line-height: 1.35;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .retry {
    appearance: none;
    border: 0;
    background: transparent;
    color: inherit;
    font: inherit;
    font-size: 9px;
    font-weight: 650;
    cursor: pointer;
    padding: 0;
    text-decoration: underline;
    white-space: nowrap;
  }
</style>
