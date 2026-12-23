<script lang="ts">
  /// 主屏 provider 卡（原型 panel--billing ph-b-card）：显示该 provider 主账号收起态；
  /// 多账号组右侧数量 chip → panel--billing-merged（合并值只在合并页聚合）。
  import type { InstanceGroup } from "./merge";
  import type { InstanceView, WindowView } from "./types";
  import { cardTone, collapsedWindows } from "./types";
  import { providerLetter, providerMeta } from "./providers";
  import { daysUntil, formatAmount, formatClock, resetLine, usageSummary } from "./format";
  import { detailForKind } from "./view-model";
  import Icon from "./Icon.svelte";
  import QuotaCell from "./QuotaCell.svelte";
  import BillingLink from "./BillingLink.svelte";

  let {
    group,
    nowMs = Date.now(),
    oncredential,
    onretry,
    anchors = {},
  }: {
    group: InstanceGroup;
    nowMs?: number;
    oncredential: (instanceId: string) => void;
    onretry: (instanceId?: string) => void;
    anchors?: { card?: string; accounts?: string; firstCellNum?: string; heroNum?: string; error?: string };
  } = $props();

  const instances = $derived(group.instances);
  const primary = $derived(instances[0]);
  const merged = $derived(group.merged);
  const kind = $derived(group.kind);
  const meta = $derived(providerMeta(kind));
  const title = $derived(merged ? meta.name : (primary?.title ?? meta.name));
  const tone = $derived(primary ? cardTone(primary) : "unavailable");
  const cells = $derived(primary ? collapsedWindows(primary) : []);
  const balance = $derived(primary?.balance ?? null);
  const chip = $derived(instances.some((item) => item.supports_usage && item.usage));
  const symClass = $derived(["claude", "codex", "cursor", "deepseek", "moonshot", "ollama", "openrouter"].includes(kind) ? kind : "");

  const stamp = $derived.by(() => {
    if (primary?.last_success_ms != null) return formatClock(primary.last_success_ms);
    return primary?.state === "unconfigured" ? "未配置" : "—";
  });

  const tag = $derived.by(() => {
    if (!primary) return "";
    if (primary.state === "stale") return "旧数据";
    if (primary.error_text && !primary.balance) return "查询失败";
    if (tone === "exhausted") return "已限流";
    return "";
  });

  const hero = $derived.by(() => {
    if (!balance) return null;
    const value = balance.included?.remaining ?? balance.purchased;
    const sub = balance.included
      ? `本周期剩余 ${daysUntil(balance.included.period?.end_ms, nowMs) ?? "—"} 天 · ${resetLine(balance.included.period?.end_ms, nowMs)}`
      : "余额型 · 无周期窗口";
    return {
      num: formatAmount(value, balance.currency),
      label: balance.included ? "内含额度" : "账户余额",
      cur: balance.currency !== "USD" ? balance.currency : "",
      sub,
    };
  });

  const summary = $derived.by(() => {
    const windows = balance?.windows ?? [];
    if (windows.length > 3) {
      return `共 ${windows.length} 个窗口（含 ${windows.slice(3).map((item) => item.title).join("、")}）· 点击查看全部`;
    }
    if (primary?.supports_usage && primary.usage) return usageSummary(primary.usage.totals);
    return "";
  });

  const placeholder: WindowView = {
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

  function needsCredential(instance: InstanceView): boolean {
    return instance.error_kind === "unauthorized" || instance.error_kind === "forbidden";
  }
</script>

<article
  class="ph-b-card"
  class:merged
  data-testid="billing-card"
  data-instance={merged ? group.key : (primary?.id ?? kind)}
  data-kind={kind}
  data-tone={tone}
  data-od-id={anchors.card}
>
  <div class="ph-b-headrow">
    <BillingLink to={detailForKind(kind)} class="ph-b-head ph-b-open" title={`查看 ${title} 详情`}>
      <span class={`ph-b-sym ${symClass}`.trim()} aria-hidden="true">{providerLetter(kind)}</span>
      <span class="ph-b-name" title={`${title} · ${kind}`}>{title}</span>
      {#if chip}<span class="ph-b-chip ph-chip accent">含用量明细</span>{/if}
      {#if tag}<span class="ph-b-tag">{tag}</span>{/if}
      <span class="ph-b-dot"></span><span class="ph-b-stamp">{stamp}</span>
      <span class="ph-b-chev"><Icon name="chevron-down" size={12} /></span>
    </BillingLink>
    {#if merged}
      <BillingLink
        to="merged"
        params={{ kind }}
        class="ph-b-countlink"
        title={`查看 ${title} 合并卡（${instances.length} 个账号）`}
        anchorId={anchors.accounts}
      >{instances.length} 个账号</BillingLink>
    {/if}
  </div>

  {#if primary && primary.error_text}
    <div class="ph-b-err" data-testid="card-error" data-od-id={anchors.error}>
      <Icon name="warning" size={13} />
      <span class="txt">{primary.error_text}</span>
      {#if needsCredential(primary)}
        <button type="button" class="retry" onclick={() => oncredential(primary.id)}>更新凭据</button>
      {:else}
        <button type="button" class="retry" onclick={() => onretry(primary.id)}>重试</button>
      {/if}
    </div>
  {/if}

  {#if primary}
    {#if primary.state === "unconfigured"}
      <div class="ph-b-summary">配置凭据后查看额度</div>
    {:else if balance}
      {#if cells.length > 0}
        <div class="ph-b-cells" style={`--cols:${cells.length}`}>
          {#each cells as item, index (item.id)}
            <QuotaCell window={item} compact={cells.length >= 3} {nowMs} numAnchorId={index === 0 ? anchors.firstCellNum : undefined} />
          {/each}
        </div>
      {:else if hero}
        <div class="ph-b-hero">
          <b class="ph-b-hnum" data-od-id={anchors.heroNum}>{hero.num}</b>
          <span class="ph-b-hlabel">{hero.label}</span>
          {#if hero.cur}<span class="ph-b-hcur">{hero.cur}</span>{/if}
        </div>
        <div class="ph-b-hsub">{hero.sub}</div>
      {/if}
    {:else if primary.state === "error" || primary.state === "loading"}
      <div class="ph-b-cells" style="--cols:1">
        <QuotaCell window={placeholder} note={primary.state === "loading" ? "查询中…" : "查询失败"} {nowMs} />
      </div>
    {/if}
    {#if summary}<div class="ph-b-summary">{summary}</div>{/if}
  {/if}
</article>
