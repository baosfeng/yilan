<script lang="ts">
  /// 额度页页头（原型 panel--billing / panel--billing-empty）：标题 + 最近刷新 + 管理 + 刷新。
  import Icon from "./Icon.svelte";
  import BillingLink from "./BillingLink.svelte";

  let {
    generated,
    paused,
    refreshing,
    onrefresh,
    anchors = "main",
  }: {
    generated: string;
    paused: boolean;
    refreshing: boolean;
    onrefresh: () => void;
    anchors?: "main" | "empty";
  } = $props();

  const ids = $derived(
    anchors === "main"
      ? { head: "bl-head", title: "bl-title", updated: "bl-updated", manage: "bl-manage", refresh: "bl-refresh" }
      : { head: "be-head", title: "be-title", updated: undefined, manage: "be-manage", refresh: undefined },
  );
</script>

<header class="ph-head" data-od-id={ids.head}>
  <h1 class="ph-h1" data-od-id={ids.title}>额度</h1>
  <span class="ph-muted" data-od-id={ids.updated}>最近刷新 {generated}</span>
  {#if paused}<span class="ph-chip warn">已暂停</span>{/if}
  <span class="ph-spring"></span>
  <BillingLink to="instances" class="ph-btn" title="管理额度来源（实例 / 凭据 / 提醒）" anchorId={ids.manage}>
    <Icon name="gear" size={13} />管理
  </BillingLink>
  {#if anchors === "main"}
    <button
      type="button"
      class="ph-btn icon"
      class:is-spinning={refreshing}
      aria-label="刷新额度"
      title="刷新额度（force）"
      aria-busy={refreshing}
      disabled={refreshing}
      onclick={onrefresh}
      data-od-id={ids.refresh}
    >
      <Icon name="refresh" size={13} />
    </button>
  {/if}
</header>
