<script lang="ts">
  /// 多账号合并卡（原型 panel--billing-merged）：
  /// 收起：按 id 对齐窗口后的剩余汇总（有同单位金额按限额加权，否则均值）+ 均匀消耗线；
  /// 展开：按账号列出各自窗口、错误、更新时间与凭据 / 重试入口。只读现有快照。
  import type { InstanceGroup, MergedWindow } from "./merge";
  import { mergeBalances, mergedTone, mergeWindows, toneOfInstance } from "./merge";
  import type { InstanceView } from "./types";
  import { providerLetter, providerMeta } from "./providers";
  import { formatAmount, formatClock, formatQuotaPercent, formatResetAt, resetLine, windowUsageText } from "./format";
  import { mergedPace, paceForWindow, paceLabel, paceTitle } from "./pace";
  import { detailForKind } from "./view-model";
  import Icon from "./Icon.svelte";
  import QuotaCell from "./QuotaCell.svelte";
  import BillingLink from "./BillingLink.svelte";

  let {
    group,
    nowMs = Date.now(),
    oncredential,
    onretry,
  }: {
    group: InstanceGroup;
    nowMs?: number;
    oncredential: (instanceId: string) => void;
    onretry: (instanceId?: string) => void;
  } = $props();

  let expanded = $state(true);

  const instances = $derived(group.instances);
  const kind = $derived(group.kind);
  const meta = $derived(providerMeta(kind));
  const merged = $derived(mergeWindows(instances, nowMs));
  /// 合并格只放多账号共有 / 有重叠的窗口（5 小时、每周）；单账号独有窗口进按账号列表。
  const shared = $derived(merged.filter((item) => item.contributors > 1));
  const cellSource = $derived(shared.length > 0 ? shared : merged);
  const cells = $derived(cellSource.slice(0, 3));
  const tone = $derived(mergedTone(instances));
  const balanceSum = $derived(mergeBalances(instances));
  const errorCount = $derived(instances.filter((item) => !!item.error_text).length);
  const firstError = $derived(instances.find((item) => !!item.error_text) ?? null);
  const staleCount = $derived(instances.filter((item) => item.state === "stale").length);
  const title = $derived(meta.name !== kind ? meta.name : (instances[0]?.title ?? kind));
  const stamp = $derived.by(() => {
    const times = instances.map((item) => item.last_success_ms).filter((value): value is number => value != null);
    return times.length > 0 ? formatClock(Math.max(...times)) : "—";
  });

  function accountSlug(id: string): string {
    const at = id.indexOf("::");
    return at < 0 ? "main" : id.slice(at + 2);
  }

  function accountAnchor(id: string): string | undefined {
    const slug = accountSlug(id);
    return ["main", "work", "backup"].includes(slug) ? `bm-acct-${slug}` : undefined;
  }

  function dotTone(tone: string): string {
    if (tone === "danger" || tone === "exhausted") return "danger";
    if (tone === "warn") return "warn";
    if (tone === "normal") return "normal";
    return "";
  }

  function creditParams(id: string): Record<string, string> {
    return { from: "merged", instance: id, provider: kind };
  }

  function detailParams(id: string): Record<string, string> {
    return id !== kind ? { instance: id } : {};
  }

  function needsCredential(instance: InstanceView): boolean {
    return instance.error_kind === "unauthorized" || instance.error_kind === "forbidden";
  }

  /// 合并格下方汇总行：已用（1 - 合并剩余）+ 最低剩余 + 贡献账号数。
  function detailOf(item: MergedWindow): string {
    const parts: string[] = [];
    parts.push(item.remaining == null ? "已用 —" : `已用 ${formatQuotaPercent(1 - item.remaining)}`);
    if (item.worst_remaining != null && item.remaining != null && item.worst_remaining < item.remaining - 1e-9) {
      parts.push(`最低剩余 ${formatQuotaPercent(item.worst_remaining)}`);
    }
    if (item.contributors !== item.accounts) parts.push(`${item.contributors}/${item.accounts} 账号`);
    return parts.join(" · ");
  }

  function balanceLine(instance: InstanceView): string {
    const balance = instance.balance;
    if (!balance) return "";
    const parts: string[] = [];
    if (balance.included) {
      parts.push(`内含 ${formatAmount(balance.included.remaining, balance.currency)} / ${formatAmount(balance.included.allowance, balance.currency)}`);
      if (balance.included.period) parts.push(`${formatResetAt(balance.included.period.end_ms, nowMs)} 重置`);
    }
    if (balance.purchased != null) parts.push(`已购 ${formatAmount(balance.purchased, balance.currency)}`);
    return parts.join(" · ");
  }
</script>

<article
  class="ph-b-card merged"
  class:expanded
  data-testid="billing-merged-card"
  data-instance={group.key}
  data-kind={kind}
  data-tone={tone}
  data-od-id={`bm-card-${kind}`}
>
  <button
    type="button"
    class="ph-b-head"
    aria-expanded={expanded}
    title={expanded ? "点击标题行收起" : "点击标题行展开"}
    onclick={() => (expanded = !expanded)}
    data-od-id="bm-toggle"
  >
    <span class={`ph-b-sym ${kind}`} aria-hidden="true">{providerLetter(kind)}</span>
    <span class="ph-b-name" title={`${title} · ${kind} · ${instances.length} 个账号`}>{title}</span>
    <span class="ph-b-count-chip" data-testid="merged-count">{instances.length} 个账号</span>
    {#if errorCount > 0}<span class="ph-b-tag ph-b-tag-danger">{errorCount} 异常</span>{/if}
    {#if staleCount > 0}<span class="ph-b-tag">旧数据</span>{/if}
    <span class="ph-b-dot"></span><span class="ph-b-stamp">{stamp}</span>
    <span class="ph-b-chev"><Icon name="chevron-down" size={12} /></span>
  </button>

  {#if cells.length > 0}
    <div class="ph-b-cells" style={`--cols:${cells.length}`} data-od-id="bm-cells">
      {#each cells as item, index (item.id)}
        <QuotaCell
          window={item}
          pace={mergedPace(item.sources, item.weights, item.remaining, nowMs)}
          detail={detailOf(item)}
          hidePaceText={true}
          {nowMs}
          anchorId={index < 2 ? `bm-cell-${index + 1}` : undefined}
        />
      {/each}
    </div>
  {:else if balanceSum.remaining != null}
    <div class="ph-b-hero">
      <b class="ph-b-hnum">{formatAmount(balanceSum.remaining, balanceSum.currency ?? "USD")}</b>
      <span class="ph-b-hlabel">合计余额 · {balanceSum.contributors}/{balanceSum.accounts} 账号</span>
      {#if balanceSum.currency && balanceSum.currency !== "USD"}<span class="ph-b-hcur">{balanceSum.currency}</span>{/if}
    </div>
    <div class="ph-b-hsub">同币种余额求和 · 展开按账号查看</div>
  {:else if firstError}
    <div class="ph-b-err" data-testid="merged-error">
      <Icon name="warning" size={13} />
      <span class="txt">{firstError.error_text}</span>
      {#if needsCredential(firstError)}
        <button type="button" class="retry" onclick={() => oncredential(firstError.id)}>更新凭据</button>
      {:else}
        <button type="button" class="retry" onclick={() => onretry(firstError.id)}>重试</button>
      {/if}
    </div>
  {/if}

  {#if expanded}
    <div class="ph-b-exp" data-testid="merged-expanded" data-od-id="bm-exp">
      <div class="ph-b-shead">
        <span>按账号</span><span class="ph-b-shead-sp"></span>
        <span class="note">{instances.length} 个账号 · 点击账号查看详情</span>
      </div>
      {#each instances as inst (inst.id)}
        {@const instTone = toneOfInstance(inst)}
        {@const slug = accountSlug(inst.id)}
        <div class="ph-b-acct" data-testid="merged-account" data-account-id={inst.id} data-od-id={accountAnchor(inst.id)}>
          {#if inst.error_text && needsCredential(inst)}
            <BillingLink to="credential" params={creditParams(inst.id)} class="ph-b-ahead ph-b-aopen" title={`更新 ${inst.title} 凭据`}>
              <span class={`ph-b-adot ${dotTone(instTone)}`.trim()}></span>
              <span class="ph-b-aname" title={`${inst.title} · ${inst.id}`}>{inst.title}</span>
              {#if inst.state === "stale"}<span class="ph-b-atag">旧数据</span>{/if}
              {#if inst.error_text}<span class="ph-b-atag bad">异常</span>{/if}
              <span class="ph-b-astamp">{inst.last_success_ms != null ? formatClock(inst.last_success_ms) : "—"}</span>
              <span class="ph-b-chev"><Icon name="chevron-down" size={12} /></span>
            </BillingLink>
          {:else}
            <BillingLink to={detailForKind(kind)} params={detailParams(inst.id)} class="ph-b-ahead ph-b-aopen" title={`查看 ${inst.title} 详情`}>
              <span class={`ph-b-adot ${dotTone(instTone)}`.trim()}></span>
              <span class="ph-b-aname" title={`${inst.title} · ${inst.id}`}>{inst.title}</span>
              {#if inst.state === "stale"}<span class="ph-b-atag">旧数据</span>{/if}
              {#if inst.error_text}<span class="ph-b-atag bad">异常</span>{/if}
              <span class="ph-b-astamp">{inst.last_success_ms != null ? formatClock(inst.last_success_ms) : "—"}</span>
              <span class="ph-b-chev"><Icon name="chevron-down" size={12} /></span>
            </BillingLink>
          {/if}
          {#if inst.error_text}
            <div class="ph-b-aerr" data-od-id={slug === "backup" ? "bm-acct-backup-error" : undefined}>
              <span class="txt">{inst.error_text}</span>
              {#if needsCredential(inst)}
                <BillingLink to="credential" params={creditParams(inst.id)} class="retry">更新凭据</BillingLink>
              {:else}
                <button type="button" class="retry" onclick={() => onretry(inst.id)}>重试</button>
              {/if}
            </div>
          {/if}
          {#if inst.balance}
            {#if inst.balance.windows.length > 0}
              {#each inst.balance.windows as w (w.id)}
                {@const wp = paceForWindow(w, nowMs)}
                <div class="ph-b-wrow" data-level={w.level} data-testid="merged-window-row">
                  <span class="ph-b-wname" title={w.title}>{w.title}</span>
                  <span class="ph-b-wval">{formatQuotaPercent(w.remaining)}</span>
                  <span class="ph-b-wusage">{windowUsageText(w) || (w.remaining == null ? "数据不可得" : "—")}</span>
                  <span class="ph-b-wreset">
                    {#if wp}<span class="ph-b-wpace" class:ahead={wp.state === "ahead"} title={paceTitle(wp)}>{paceLabel(wp)}</span> · {/if}
                    {#if w.badge}<b class="ph-b-wbadge">{w.badge}</b>{/if}{resetLine(w.resets_at_ms, nowMs)}
                  </span>
                </div>
              {/each}
            {:else if balanceLine(inst)}
              <div class="ph-b-detail-line">{balanceLine(inst)}</div>
            {/if}
          {:else if !inst.error_text}
            <div class="ph-b-aempty">{inst.state === "loading" ? "查询中…" : "暂无数据"}</div>
          {/if}
        </div>
      {/each}
      <div class="ph-b-actions" role="group" aria-label="合并卡操作" data-od-id="bm-actions">
        <BillingLink to={detailForKind(kind)} class="ph-b-act" anchorId="bm-act-detail">查看 {meta.name} 详情</BillingLink>
        <button type="button" class="ph-b-act" onclick={() => oncredential(instances[0]?.id ?? kind)} data-od-id="bm-act-cred">更新凭据</button>
        <BillingLink to="instances" class="ph-b-act" anchorId="bm-act-manage">管理来源</BillingLink>
        <BillingLink to={null} class="ph-b-act" anchorId="bm-act-back">返回额度</BillingLink>
      </div>
      <div class="ph-b-legend" data-od-id="bm-legend">竖线 = 均匀消耗线（按窗口已过时间）· ↑ 超前 = 消耗快于均匀节奏 · ↓ 落后 · 合并剩余为账号均值（有同单位金额时按限额加权）</div>
    </div>
  {/if}
</article>
