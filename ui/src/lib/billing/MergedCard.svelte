<script lang="ts">
  /// 多账号合并卡：同一 provider 的多个可见实例合成一张卡。
  /// 收起：按 id 对齐窗口后的剩余/已用汇总（有金额明细按限额加权，否则均值）+ 均匀消耗线 + 最低剩余；
  /// 展开：按账号列出各自的窗口、错误、更新时间与凭据/重试入口。不新增命令类型，只读现有快照。
  import type { InstanceGroup, MergedWindow } from "./merge";
  import { mergeBalances, mergedTone, mergeWindows, toneOfInstance } from "./merge";
  import type { InstanceView } from "./types";
  import { providerMeta } from "./providers";
  import {
    formatAmount,
    formatClock,
    formatQuotaPercent,
    formatResetAt,
    resetLine,
    windowUsageText,
  } from "./format";
  import { mergedPace, paceForWindow, paceShort, paceTitle } from "./pace";
  import Icon from "./Icon.svelte";
  import QuotaCell from "./QuotaCell.svelte";

  let {
    group,
    expanded = false,
    ontoggle,
    onretry,
    oncredential,
    nowMs = Date.now(),
  }: {
    group: InstanceGroup;
    expanded?: boolean;
    ontoggle: () => void;
    onretry: () => void;
    oncredential: (id: string) => void;
    nowMs?: number;
  } = $props();

  const instances = $derived(group.instances);
  const merged = $derived(mergeWindows(instances, nowMs));
  const cells = $derived(merged.slice(0, 3));
  const tone = $derived(mergedTone(instances));
  const balanceSum = $derived(mergeBalances(instances));
  const errorCount = $derived(instances.filter((item) => !!item.error_text).length);
  const firstError = $derived(instances.find((item) => !!item.error_text) ?? null);
  const staleCount = $derived(instances.filter((item) => item.state === "stale").length);
  const compact = $derived(cells.length >= 3 && cells.some((item) => !!item.badge));
  const stamp = $derived.by(() => {
    const times = instances
      .map((item) => item.last_success_ms)
      .filter((value): value is number => value != null);
    return times.length > 0 ? formatClock(Math.max(...times)) : "—";
  });
  const title = $derived.by(() => {
    const meta = providerMeta(group.kind);
    if (meta.name !== group.kind) return meta.name;
    return instances[0]?.title ?? group.kind;
  });

  /// 合并格下方的汇总行：已用（1 - 合并剩余）+ 最低剩余（有账号更低时）+ 贡献账号数（有缺失时）。
  function detailOf(item: MergedWindow): string {
    const parts: string[] = [];
    parts.push(item.remaining == null ? "已用 —" : `已用 ${formatQuotaPercent(1 - item.remaining)}`);
    if (item.worst_remaining != null && item.remaining != null && item.worst_remaining < item.remaining - 1e-9) {
      parts.push(`最低剩余 ${formatQuotaPercent(item.worst_remaining)}`);
    }
    if (item.contributors !== item.accounts) parts.push(`${item.contributors}/${item.accounts} 账号`);
    return parts.join(" · ");
  }

  /// 余额型（没有窗口的）账号的明细行（与 InstanceCard 的 hero-sub 同口径）。
  function balanceLine(instance: InstanceView): string {
    const balance = instance.balance;
    if (!balance) return "";
    const parts: string[] = [];
    if (balance.included) {
      parts.push(
        `内含 ${formatAmount(balance.included.remaining, balance.currency)} / ${formatAmount(balance.included.allowance, balance.currency)}`,
      );
      if (balance.included.period) {
        parts.push(`${formatResetAt(balance.included.period.end_ms, nowMs)} 重置`);
      }
    }
    if (balance.purchased != null) parts.push(`已购 ${formatAmount(balance.purchased, balance.currency)}`);
    return parts.join(" · ");
  }

  function needsCredential(instance: InstanceView): boolean {
    return instance.error_kind === "unauthorized" || instance.error_kind === "forbidden";
  }
</script>

<article
  class="card merged"
  class:expanded
  data-testid="billing-merged-card"
  data-instance={group.key}
  data-kind={group.kind}
  data-tone={tone}
>
  <button
    type="button"
    class="head"
    aria-expanded={expanded}
    onclick={ontoggle}
    data-testid="merged-head"
  >
    <span class="sym"><Icon name={instances[0]?.symbol ?? "dot"} size={14} /></span>
    <span class="name" title={`${title} · ${group.kind} · ${instances.length} 个账号`}>{title}</span>
    <span class="count-chip" data-testid="merged-count">{instances.length} 个账号</span>
    {#if staleCount > 0}<span class="tag">旧数据</span>{/if}
    {#if errorCount > 0}<span class="tag err-tag">{errorCount} 异常</span>{/if}
    <span class="dot"></span>
    <span class="stamp">{stamp}</span>
    <span class="chev"><Icon name={expanded ? "chevron-up" : "chevron-down"} size={12} /></span>
  </button>

  {#if merged.length > 0}
    <div class="cells" style={`--cols:${cells.length}`}>
      {#each cells as item (item.id)}
        {@const mergedPaceValue = mergedPace(item.sources, item.weights, item.remaining, nowMs)}
        <QuotaCell
          window={item}
          pace={mergedPaceValue}
          {compact}
          {nowMs}
          detail={detailOf(item)}
        />
      {/each}
    </div>
  {:else if balanceSum.remaining != null}
    <div class="hero">
      <b class="hero-num">{formatAmount(balanceSum.remaining, balanceSum.currency ?? "USD")}</b>
      <span class="hero-label">合计余额 · {balanceSum.contributors}/{balanceSum.accounts} 账号</span>
      {#if balanceSum.currency && balanceSum.currency !== "USD"}<span class="cur">{balanceSum.currency}</span>{/if}
    </div>
    <div class="hero-sub">同币种余额求和 · 展开按账号查看</div>
  {:else if instances.some((item) => item.balance) && !firstError}
    <div class="hero-sub">多币种账号，不跨币种求和 · 展开按账号查看</div>
  {/if}

  {#if firstError && merged.length === 0 && balanceSum.remaining == null}
    <div class="err" data-testid="merged-error">
      <Icon name="warning" size={13} />
      <span class="err-text">{firstError.error_text}</span>
      {#if needsCredential(firstError)}
        <button type="button" class="retry" onclick={() => oncredential(firstError.id)}>更新凭据</button>
      {:else}
        <button type="button" class="retry" onclick={onretry}>重试</button>
      {/if}
    </div>
  {/if}

  {#if expanded}
    <div class="expanded" data-testid="merged-expanded">
      <div class="shead">
        <span>按账号</span>
        <span class="sp"></span>
        <span class="note">{instances.length} 个账号 · 点击标题行收起</span>
      </div>
      {#each instances as inst (inst.id)}
        {@const instTone = toneOfInstance(inst)}
        <div class="acct" data-testid="merged-account" data-account-id={inst.id}>
          <div class="ahead">
            <span class="adot" data-tone={instTone} data-state={inst.state}></span>
            <span class="aname" title={`${inst.title} · ${inst.id}`}>{inst.title}</span>
            {#if inst.state === "stale"}<span class="atag">旧数据</span>{/if}
            {#if inst.error_text}<span class="atag bad">异常</span>{/if}
            <span class="astamp">{inst.last_success_ms != null ? formatClock(inst.last_success_ms) : "—"}</span>
          </div>
          {#if inst.error_text}
            <div class="aerr">
              <span class="aerr-text">{inst.error_text}</span>
              {#if needsCredential(inst)}
                <button type="button" class="retry" onclick={() => oncredential(inst.id)}>更新凭据</button>
              {:else}
                <button type="button" class="retry" onclick={onretry}>重试</button>
              {/if}
            </div>
          {/if}
          {#if inst.balance}
            {#if inst.balance.windows.length > 0}
              {#each inst.balance.windows as w (w.id)}
                {@const wp = paceForWindow(w, nowMs)}
                <div class="wrow" data-level={w.level} data-testid="merged-window-row">
                  <span class="wname" title={w.title}>{w.title}</span>
                  <span class="wval">{formatQuotaPercent(w.remaining)}</span>
                  <span class="wusage">{windowUsageText(w) || (w.remaining == null ? "数据不可得" : "")}</span>
                  <span class="wreset">
                    {#if wp}<span class="wpace" data-state={wp.state} title={paceTitle(wp)}>{paceShort(wp)}</span> · {/if}
                    {#if w.badge}<b class="wbadge">{w.badge}</b>{/if}
                    {resetLine(w.resets_at_ms)}
                  </span>
                </div>
              {/each}
            {:else if balanceLine(inst)}
              <div class="abalance">{balanceLine(inst)}</div>
            {/if}
          {:else if !inst.error_text}
            <div class="aempty">{inst.state === "loading" ? "查询中…" : "暂无数据"}</div>
          {/if}
        </div>
      {/each}
      <div class="legend" data-testid="pace-legend">
        竖线 = 均匀消耗线（按窗口已过时间）· ↑ 超前 = 消耗快于均匀节奏 · ↓ 落后 · 合并剩余为账号均值（有同单位金额时按限额加权）
      </div>
    </div>
  {/if}
</article>

<style>
  .card {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 8px 10px 9px;
    border-radius: var(--r-card);
    background: var(--card);
    border: 0.5px solid var(--hairline);
    box-shadow: inset 0 0.5px 0 var(--card-highlight);
    min-width: 0;
  }

  .card.expanded {
    border-color: color-mix(in srgb, var(--accent) 38%, var(--hairline));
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
    gap: 6px;
    font: inherit;
    color: var(--ink);
    text-align: left;
    cursor: pointer;
    min-width: 0;
  }

  .head:focus-visible {
    outline: 2px solid color-mix(in srgb, var(--accent) 55%, transparent);
    outline-offset: 2px;
    border-radius: 4px;
  }

  .sym { display: inline-flex; color: var(--ink-2); }
  [data-tone="danger"] .sym, [data-tone="exhausted"] .sym { color: var(--danger); }
  [data-tone="warn"] .sym { color: var(--warning); }

  .name {
    font-size: 12.5px;
    line-height: 1.25;
    font-weight: 650;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
  }

  .count-chip {
    font-size: 11px;
    line-height: 1.3;
    padding: 1px 5px;
    border-radius: 5px;
    background: var(--accent-tint);
    color: var(--accent-ink);
    font-weight: 650;
    white-space: nowrap;
    flex: 0 0 auto;
  }

  .tag {
    font-size: 11px;
    padding: 1px 5px;
    border-radius: 5px;
    background: var(--warning-tint);
    color: var(--warning);
    white-space: nowrap;
    line-height: 1.3;
    flex: 0 0 auto;
  }

  .tag.err-tag {
    background: var(--danger-tint);
    color: var(--danger);
  }

  .dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    margin-left: auto;
    background: var(--ink-3);
    flex: 0 0 auto;
  }

  [data-tone="normal"] .dot { background: var(--success-fill); }
  [data-tone="warn"] .dot { background: var(--warning-fill); }
  [data-tone="danger"] .dot, [data-tone="exhausted"] .dot { background: var(--danger-fill); }

  .stamp {
    font-family: var(--font-mono);
    font-size: 11px;
    line-height: 1.2;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .chev { display: inline-flex; color: var(--ink-3); width: 12px; }

  .cells {
    display: grid;
    grid-template-columns: repeat(var(--cols, 1), minmax(0, 1fr));
    gap: 8px;
    min-width: 0;
  }

  .hero { display: flex; align-items: baseline; gap: 5px; min-width: 0; }

  .hero-num {
    font-family: var(--font-num);
    font-size: 21px;
    font-weight: 650;
    letter-spacing: -0.02em;
    font-variant-numeric: tabular-nums;
    line-height: 1.15;
  }

  .hero-label { font-size: 11.5px; color: var(--ink-3); }
  .cur { font-size: 11px; color: var(--ink-3); margin-left: auto; }

  .hero-sub {
    font-size: 11px;
    line-height: 1.35;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .err {
    display: flex;
    align-items: flex-start;
    gap: 6px;
    padding: 4px 7px;
    border-radius: 7px;
    background: var(--danger-tint);
    color: var(--danger);
    min-width: 0;
  }

  .err :global(svg) { margin-top: 1px; }

  .err-text, .aerr-text {
    flex: 1;
    font-size: 11.5px;
    line-height: 1.4;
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
    font-size: 11.5px;
    font-weight: 650;
    cursor: pointer;
    padding: 2px 2px;
    text-decoration: underline;
    white-space: nowrap;
  }

  .expanded {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding-top: 6px;
    border-top: 0.5px dashed var(--hairline);
  }

  .shead {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 11.5px;
    font-weight: 600;
    color: var(--ink-3);
    letter-spacing: 0.02em;
    min-height: 18px;
  }

  .sp { flex: 1; }

  .note {
    font-size: 11px;
    font-weight: 400;
    color: var(--ink-3);
    white-space: nowrap;
  }

  .acct {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding-top: 4px;
    min-width: 0;
  }

  .ahead {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 22px;
    min-width: 0;
  }

  .adot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--ink-3);
    flex: 0 0 auto;
  }

  .adot[data-tone="normal"] { background: var(--success-fill); }
  .adot[data-tone="warn"] { background: var(--warning-fill); }
  .adot[data-tone="danger"], .adot[data-tone="exhausted"] { background: var(--danger-fill); }
  .adot[data-state="error"], .adot[data-state="stale"] { background: var(--danger-fill); }

  .aname {
    font-size: 12.5px;
    font-weight: 650;
    color: var(--ink);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
  }

  .atag {
    font-size: 11px;
    padding: 1px 5px;
    border-radius: 5px;
    background: var(--warning-tint);
    color: var(--warning);
    line-height: 1.3;
    white-space: nowrap;
  }

  .atag.bad { background: var(--danger-tint); color: var(--danger); }

  .astamp {
    margin-left: auto;
    font-family: var(--font-mono);
    font-size: 11px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }

  .aerr {
    display: flex;
    align-items: flex-start;
    gap: 6px;
    padding: 3px 6px;
    border-radius: 6px;
    background: var(--danger-tint);
    color: var(--danger);
    min-width: 0;
  }

  .wrow {
    display: grid;
    grid-template-columns: 78px 50px minmax(0, 1fr) auto;
    align-items: baseline;
    gap: 8px;
    min-height: 17px;
    font-size: 11.5px;
    line-height: 1.35;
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
    font-weight: 600;
    font-size: 12px;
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

  .wbadge { color: var(--danger); font-weight: 600; margin-right: 3px; }

  .wpace { font-variant-numeric: tabular-nums; font-weight: 600; color: var(--ink-3); }
  .wpace[data-state="ahead"] { color: var(--warning); }

  .abalance, .aempty { font-size: 11.5px; line-height: 1.4; color: var(--ink-3); }

  .legend {
    font-size: 11px;
    line-height: 1.4;
    color: var(--ink-3);
    padding-top: 2px;
  }
</style>
