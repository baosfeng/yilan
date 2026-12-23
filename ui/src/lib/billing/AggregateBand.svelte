<script lang="ts">
  /// 顶部聚合带（原型 ph-b-band）：只做计数与极值（契约口径），不做加权 / 均值 / 跨实例求和。
  /// 收起一行看全关键数字；展开给全部计数（一屏看全）。
  import type { Aggregate, InstanceView } from "./types";
  import { formatClock, formatQuotaPercent } from "./format";
  import Icon from "./Icon.svelte";

  let {
    aggregate,
    instances,
    paused,
    retryAfterMs,
    open = false,
    ontoggle,
    anchorId = undefined,
  }: {
    aggregate: Aggregate;
    instances: InstanceView[];
    paused: boolean;
    retryAfterMs: number | null;
    open?: boolean;
    ontoggle: () => void;
    anchorId?: string;
  } = $props();

  /// 最低剩余来自某个实例的某个窗口；聚合只给实例 id，窗口名在实例里回查。
  const lowest = $derived.by(() => {
    if (aggregate.min_remaining == null) return null;
    const instance = instances.find((item) => item.id === aggregate.min_instance_id);
    let title = "";
    let min: number | null = null;
    for (const w of instance?.balance?.windows ?? []) {
      if (w.remaining == null) continue;
      if (min == null || w.remaining < min) {
        min = w.remaining;
        title = w.title;
      }
    }
    return {
      instance: instance?.title ?? aggregate.min_instance_id ?? "—",
      window: title,
      text: formatQuotaPercent(aggregate.min_remaining),
    };
  });
  const retryLabel = $derived(
    retryAfterMs && retryAfterMs > Date.now()
      ? `${Math.max(1, Math.ceil((retryAfterMs - Date.now()) / 1000))} 秒后重试`
      : "",
  );
  const nextReset = $derived(aggregate.next_reset_ms ? formatClock(aggregate.next_reset_ms) : "—");
</script>

<button
  type="button"
  class="ph-b-band"
  aria-expanded={open}
  aria-label="额度汇总，点击展开全部计数"
  onclick={ontoggle}
  data-od-id={anchorId}
>
  <span class="line">
    <span class="strong">{aggregate.instance_count} 个实例</span>
    <span class="sep">·</span>
    <span>{aggregate.window_count} 窗口</span>
    {#if aggregate.unavailable_count > 0}
      <span class="sep">·</span><span class="muted">不可得 {aggregate.unavailable_count}</span>
    {/if}
    {#if aggregate.exhausted_count > 0}
      <span class="sep">·</span><span class="danger">用尽 {aggregate.exhausted_count}</span>
    {/if}
    {#if aggregate.low_count > 0}
      <span class="sep">·</span><span class="warn">偏低 {aggregate.low_count}</span>
    {/if}
    {#if aggregate.danger_count > 0 && aggregate.low_count === 0 && aggregate.exhausted_count === 0}
      <span class="sep">·</span><span class="danger">危险 {aggregate.danger_count}</span>
    {/if}
    {#if lowest}
      <span class="sep">·</span><span>最低 <b class="min">{lowest.text}</b></span>
    {/if}
    {#if aggregate.next_reset_ms}
      <span class="sep">·</span><span class="muted">重置 {nextReset}</span>
    {/if}
    {#if paused}
      <span class="sep">·</span><span class="warn">已暂停</span>
    {/if}
    {#if retryLabel}
      <span class="sep">·</span><span class="danger">{retryLabel}</span>
    {/if}
    <span class="chev"><Icon name="chevron-down" size={12} /></span>
  </span>
  <span class="ext">
    <span class="ph-b-grid">
      <span class="ph-b-stat"><span class="k">实例</span><b>{aggregate.instance_count}</b></span>
      <span class="ph-b-stat"><span class="k">可见</span><b>{aggregate.visible_count}</b></span>
      <span class="ph-b-stat"><span class="k">窗口</span><b>{aggregate.window_count}</b></span>
      <span class="ph-b-stat"><span class="k">不可得</span><b>{aggregate.unavailable_count}</b></span>
      <span class="ph-b-stat"><span class="k">偏低</span><b class="warn">{aggregate.low_count}</b></span>
      <span class="ph-b-stat"><span class="k">危险</span><b class="danger">{aggregate.danger_count}</b></span>
      <span class="ph-b-stat"><span class="k">用尽</span><b class="danger">{aggregate.exhausted_count}</b></span>
      <span class="ph-b-stat"><span class="k">下次重置</span><b>{nextReset}</b></span>
    </span>
    <span class="ph-b-minrow">
      最低剩余 {lowest ? lowest.text : "—"} · {lowest ? `${lowest.instance}${lowest.window ? ` ${lowest.window}` : ""}` : "—"} · 不做加权 / 均值 / 跨实例求和
    </span>
  </span>
</button>
