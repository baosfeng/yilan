<script lang="ts">
  /// 合并卡展开页（原型 panel--billing-merged）：返回条 + 按账号展开的合并卡。
  import type { BillingSnapshot } from "./types";
  import { groupInstances } from "./merge";
  import { formatClock } from "./format";
  import { providerMeta } from "./providers";
  import Icon from "./Icon.svelte";
  import BillingLink from "./BillingLink.svelte";
  import BillingToast from "./BillingToast.svelte";
  import MergedCard from "./MergedCard.svelte";

  let {
    snapshot,
    provider = "",
    nowMs = Date.now(),
    oncredential,
    onretry,
    toastText = null,
  }: {
    snapshot: BillingSnapshot | null;
    provider?: string;
    nowMs?: number;
    oncredential: (instanceId: string) => void;
    onretry: (instanceId?: string) => void;
    toastText?: string | null;
  } = $props();

  const groups = $derived(groupInstances((snapshot?.instances ?? []).filter((item) => item.visible)));
  const group = $derived(
    provider
      ? (groups.find((item) => item.kind === provider) ?? null)
      : (groups.find((item) => item.merged) ?? groups[0] ?? null),
  );
  function providerNameOf(kind: string, fallback: string): string {
    const meta = providerMeta(kind);
    return meta.name !== kind ? meta.name : fallback;
  }
  const stamp = $derived.by(() => {
    const times = (group?.instances ?? []).map((item) => item.last_success_ms).filter((value): value is number => value != null);
    return times.length > 0 ? formatClock(Math.max(...times)) : "—";
  });
</script>

<div class="rd rd-panel ph-billing-root" style="position:relative" data-view="panel/billing-merged" data-od-id="bm-root">
  <div class="ph-page ph-billing">
    <div class="ph-n-backbar" data-od-id="bm-backbar">
      <BillingLink to={null} class="ph-btn ghost" ariaLabel="返回额度列表">
        <Icon name="chevron-left" size={13} />额度
      </BillingLink>
      <span class="ph-n-crumb" data-od-id="bm-crumb">
        合并卡展开 / <b>{group?.kind ? (group.instances.length > 1 ? providerNameOf(group.kind, group.instances[0].title) : group.instances[0].title) : "—"}</b>{#if group} · {group.instances.length} 个账号{/if}
      </span>
      <span class="ph-spring"></span>
      <span class="ph-muted">{stamp} 刷新</span>
    </div>
    {#if group}
      <MergedCard {group} {nowMs} {oncredential} {onretry} />
    {:else}
      <div class="ph-b-emptywrap">
        <div class="ph-b-emptycard">
          <p class="ph-b-emptytitle">暂无可合并的账号</p>
          <p class="ph-b-emptyhint">同 provider 的多个已启用实例会在这里按账号展开。</p>
          <BillingLink to="instances" class="ph-btn primary ph-b-emptybtn">管理来源</BillingLink>
        </div>
      </div>
    {/if}
  </div>
  <BillingToast variant="panel" text={toastText} anchorId="bm-toast" />
</div>
