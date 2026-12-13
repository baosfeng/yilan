<script lang="ts">
  /// P1/P2 分类的空态页：不留白——给图标、落地时机与「这一页将包含什么」的计划项。
  import EmptyState from "../EmptyState.svelte";
  import PageHeader from "../PageHeader.svelte";
  import StatePill from "../StatePill.svelte";
  import type { SectionDef } from "../catalog";
  import { itemsOfSection } from "../catalog";

  let { section }: { section: SectionDef } = $props();

  const items = $derived(itemsOfSection(section.id).map((item) => item.label));
</script>

<PageHeader title={section.label} subtitle={section.subtitle}>
  {#snippet pill()}<StatePill tone="ghost" text="即将上线" />{/snippet}
</PageHeader>

<div class="set-stack">
  <EmptyState
    title={section.label + " 即将上线"}
    description={section.pending ?? "该页随后续里程碑落地。"}
    {items}
    note="侧栏已按最终 11 分类排好，只是这一页的内容还没接线——先占位，避免每次加页都改分组表。"
  />
</div>
