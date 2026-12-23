<script lang="ts">
  /// 额度主屏（原型 panel--billing / panel--billing-empty）：页头 + 聚合带 + provider 卡列表（每张卡都进详情）。
  import type { BillingSnapshot } from "./types";
  import { groupInstances } from "./merge";
  import { formatClock } from "./format";
  import BillingHead from "./BillingHead.svelte";
  import AggregateBand from "./AggregateBand.svelte";
  import InstanceCard from "./InstanceCard.svelte";
  import EmptyState from "./EmptyState.svelte";
  import BillingToast from "./BillingToast.svelte";

  let {
    snapshot,
    loading,
    failure,
    refreshing,
    aggregateOpen,
    nowMs,
    onrefresh,
    ontoggleAggregate,
    onretry,
    onretrycard,
    oncredential,
    toastText = null,
  }: {
    snapshot: BillingSnapshot | null;
    loading: boolean;
    failure: string | null;
    refreshing: boolean;
    aggregateOpen: boolean;
    nowMs: number;
    onrefresh: () => void;
    ontoggleAggregate: () => void;
    onretry: () => void;
    onretrycard: (instanceId?: string) => void;
    oncredential: (instanceId: string) => void;
    toastText?: string | null;
  } = $props();

  const visible = $derived((snapshot?.instances ?? []).filter((item) => item.visible));
  const groups = $derived(groupInstances(visible));
  const generated = $derived(snapshot ? formatClock(snapshot.generated_ms) : "—");
  const empty = $derived(!!snapshot && visible.length === 0);

  type CardAnchors = { card?: string; accounts?: string; firstCellNum?: string; heroNum?: string; error?: string };
  const CARD_ANCHORS: Record<string, CardAnchors> = {
    claude: { card: "bl-card-claude", accounts: "bl-claude-accounts", firstCellNum: "bl-claude-win5h" },
    codex: { card: "bl-card-codex" },
    cursor: { card: "bl-card-cursor" },
    deepseek: { card: "bl-card-deepseek", heroNum: "bl-deepseek-balance" },
    moonshot: { card: "bl-card-moonshot" },
    openrouter: { card: "bl-card-openrouter" },
    ollama: { card: "bl-card-ollama" },
    "open-design": { card: "bl-card-open-design", error: "bl-error-open-design" },
  };
  function anchorsOf(kind: string): CardAnchors {
    return CARD_ANCHORS[kind] ?? {};
  }
</script>

{#if !snapshot && loading}
  <div class="rd rd-panel ph-billing-root" data-view="panel/billing">
    <div class="ph-page ph-billing">
      <header class="ph-head"><h1 class="ph-h1">额度</h1><span class="ph-muted">加载额度…</span></header>
      <div class="ph-b-emptywrap">
        <div class="ph-b-emptycard">
          <p class="ph-b-emptytitle">加载额度…</p>
          <p class="ph-b-emptyhint">正在读取本机额度快照。</p>
        </div>
      </div>
    </div>
  </div>
{:else if failure && !snapshot}
  <div class="rd rd-panel ph-billing-root" data-view="panel/billing">
    <div class="ph-page ph-billing">
      <header class="ph-head"><h1 class="ph-h1">额度</h1><span class="ph-muted">读取失败</span></header>
      <div class="ph-b-emptywrap">
        <div class="ph-b-emptycard" data-testid="billing-failed">
          <p class="ph-b-emptytitle">额度数据不可用</p>
          <p class="ph-b-emptyhint">{failure}</p>
          <button type="button" class="ph-btn primary ph-b-emptybtn" onclick={onretry}>重试</button>
        </div>
      </div>
    </div>
  </div>
{:else if empty}
  <div class="rd rd-panel ph-billing-root" style="position:relative" data-view="panel/billing-empty" data-od-id="be-root" data-testid="billing-page">
    <div class="ph-page ph-billing">
      <BillingHead anchors="empty" {generated} paused={snapshot?.paused ?? false} {refreshing} {onrefresh} />
      <EmptyState {snapshot} />
      <BillingToast variant="panel" text={toastText} />
    </div>
  </div>
{:else}
  <div class="rd rd-panel ph-billing-root" style="position:relative" data-view="panel/billing" data-od-id="bl-root" data-testid="billing-page">
    <div class="ph-page ph-billing">
      <BillingHead anchors="main" {generated} paused={snapshot?.paused ?? false} {refreshing} {onrefresh} />
      {#if snapshot}
        <AggregateBand
          aggregate={snapshot.aggregate}
          instances={snapshot.instances}
          paused={snapshot.paused}
          retryAfterMs={snapshot.retry_after_ms}
          open={aggregateOpen}
          ontoggle={ontoggleAggregate}
          anchorId="bl-band"
        />
      {/if}
      {#if failure}
        <div class="ph-b-err" data-testid="billing-failed">
          <span class="txt">刷新失败：{failure}</span>
          <button type="button" class="retry" onclick={onretry}>重试</button>
        </div>
      {/if}
      <div class="ph-b-list" data-list data-testid="billing-list" data-od-id="bl-list">
        {#each groups as group (group.key)}
          <InstanceCard
            {group}
            {nowMs}
            oncredential={oncredential}
            onretry={onretrycard}
            anchors={anchorsOf(group.kind)}
          />
        {/each}
      </div>
    </div>
    <BillingToast variant="panel" text={toastText} anchorId="bl-toast" />
  </div>
{/if}
