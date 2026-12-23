<script lang="ts">
  /// Ollama 详情页（原型 panel--billing-expanded）：全部窗口 + 余额明细 + 用量趋势 + 按模型 Top3。
  import type { BillingSnapshot, InstanceView } from "./types";
  import { cardTone } from "./types";
  import { formatAmount, formatClock, formatResetAt } from "./format";
  import { providerLetter } from "./providers";
  import Icon from "./Icon.svelte";
  import BillingLink from "./BillingLink.svelte";
  import BillingToast from "./BillingToast.svelte";
  import CardExpanded from "./CardExpanded.svelte";

  let {
    instance,
    nowMs = Date.now(),
    onrange,
    onrefresh,
    ontoast,
    toastText = null,
  }: {
    instance: InstanceView | null;
    nowMs?: number;
    onrange: (range: string) => void;
    onrefresh: () => Promise<BillingSnapshot | null>;
    ontoast: (message: string) => void;
    toastText?: string | null;
  } = $props();

  let refreshing = $state(false);

  const title = $derived(instance?.title ?? "Ollama");
  const kind = $derived(instance?.kind ?? "ollama");
  const balance = $derived(instance?.balance ?? null);
  const stamp = $derived(instance?.last_success_ms != null ? formatClock(instance.last_success_ms) : "—");
  const detailLine = $derived.by(() => {
    if (!balance) return "";
    const parts: string[] = [];
    if (balance.included) {
      parts.push(`内含 ${formatAmount(balance.included.remaining, balance.currency)} / ${formatAmount(balance.included.allowance, balance.currency)}`);
      if (balance.included.period) parts.push(`${formatResetAt(balance.included.period.end_ms, nowMs)} 重置`);
    }
    if (balance.purchased != null) parts.push(`已购 ${formatAmount(balance.purchased, balance.currency)}`);
    return parts.join(" · ");
  });

  async function doRefresh(): Promise<void> {
    if (refreshing) return;
    refreshing = true;
    ontoast(`正在刷新 ${title} 额度…`);
    const next = await onrefresh();
    refreshing = false;
    if (!next) {
      ontoast("刷新失败 · 请稍后重试");
      return;
    }
    const fresh = next.instances.find((item) => item.kind === kind);
    ontoast(`已刷新 ${title} · ${fresh?.balance?.windows.length ?? 0} 个窗口`);
  }
</script>

<div class="rd rd-panel ph-billing-root" style="position:relative" data-view="panel/billing-expanded" data-od-id="bx-root">
  <div class="ph-page ph-billing">
    <div class="ph-n-backbar" data-od-id="bx-backbar">
      <BillingLink to={null} class="ph-btn ghost" ariaLabel="返回额度列表" anchorId="bx-back">
        <Icon name="chevron-left" size={13} />额度
      </BillingLink>
      <span class="ph-n-crumb">额度详情 / <b>{title}</b></span>
      <span class="ph-spring"></span>
      <button
        type="button"
        class="ph-btn icon"
        class:is-spinning={refreshing}
        data-refresh
        aria-label={`刷新 ${title} 额度`}
        title="刷新额度（force）"
        aria-busy={refreshing}
        disabled={refreshing}
        onclick={doRefresh}
        data-od-id="bx-refresh"
      ><Icon name="refresh" size={13} /></button>
    </div>

    {#if instance}
      <article
        class="ph-b-card expanded ph-b-detail"
        data-tone={cardTone(instance)}
        data-id={instance.id}
        data-od-id="bx-detail"
      >
        <div class="ph-b-headrow" data-od-id="bx-headrow">
          <div class="ph-b-head ph-b-open" aria-label={`${title} 额度详情`}>
            <span class={`ph-b-sym ${kind}`} aria-hidden="true">{providerLetter(kind)}</span>
            <span class="ph-b-name" title={`${title} · ${instance.id}`}>{title}</span>
            {#if instance.supports_usage && instance.usage}<span class="ph-b-chip ph-chip accent">含用量明细</span>{/if}
            {#if instance.state === "stale"}<span class="ph-b-tag">旧数据</span>{/if}
            <span class="ph-b-dot"></span><span class="ph-b-stamp" data-stamp>{stamp}</span>
          </div>
        </div>
        {#if detailLine}
          <div class="ph-b-detail-line" title="余额明细" data-od-id="bx-detail-line">{detailLine}</div>
        {/if}
        {#if instance.error_text}
          <div class="ph-b-err">
            <Icon name="warning" size={13} />
            <span class="txt">{instance.error_text}</span>
            <BillingLink to="credential" params={{ from: "ollama", instance: instance.id, provider: kind }} class="retry">更新凭据</BillingLink>
          </div>
        {/if}
        <div class="ph-b-actions" role="group" aria-label={`${title} 操作`} data-od-id="bx-actions">
          <BillingLink to="credential" params={{ from: "ollama", instance: instance.id, provider: kind }} class="ph-b-act" anchorId="bx-act-cred">更新凭据</BillingLink>
          <BillingLink to="usage-chart" class="ph-b-act" anchorId="bx-act-usage">查看用量趋势</BillingLink>
          <BillingLink to="instances" class="ph-b-act" anchorId="bx-act-manage">管理来源</BillingLink>
          <button type="button" class="ph-b-act" disabled={refreshing} onclick={doRefresh} data-od-id="bx-act-refresh">刷新</button>
        </div>
        <CardExpanded {instance} {onrange} {nowMs} anchors="ollama" />
      </article>
    {:else}
      <div class="ph-b-emptywrap">
        <div class="ph-b-emptycard">
          <p class="ph-b-emptytitle">未找到 {title} 来源</p>
          <p class="ph-b-emptyhint">在「额度来源」里添加并启用 Ollama 实例后，这里会显示全部窗口、余额明细与用量趋势。</p>
          <BillingLink to="instances" class="ph-btn primary ph-b-emptybtn">管理来源</BillingLink>
        </div>
      </div>
    {/if}
  </div>
  <BillingToast variant="panel" text={toastText} anchorId="bx-toast" />
</div>
