<script lang="ts">
  /// 顶部聚合带：只做计数与极值（契约口径），不做加权 / 均值 / 跨实例求和。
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
  }: {
    aggregate: Aggregate;
    instances: InstanceView[];
    paused: boolean;
    retryAfterMs: number | null;
    open?: boolean;
    ontoggle: () => void;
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
</script>

<button
  type="button"
  class="band"
  class:open
  aria-expanded={open}
  aria-label="额度汇总，点击展开全部计数"
  onclick={ontoggle}
  data-testid="billing-aggregate"
>
  <span class="line">
    <span class="strong">{aggregate.instance_count} 个实例</span>
    {#if aggregate.visible_count !== aggregate.instance_count}
      <span class="sep">·</span>
      <span class="muted">{aggregate.visible_count} 个已配置</span>
    {/if}
    <span class="sep">·</span>
    <span>{aggregate.window_count} 窗口</span>
    {#if aggregate.unavailable_count > 0}
      <span class="sep">·</span>
      <span class="muted">不可得 {aggregate.unavailable_count}</span>
    {/if}
    {#if aggregate.exhausted_count > 0}
      <span class="sep">·</span>
      <span class="danger">用尽 {aggregate.exhausted_count}</span>
    {:else if aggregate.danger_count > 0}
      <span class="sep">·</span>
      <span class="danger">危险 {aggregate.danger_count}</span>
    {:else if aggregate.low_count > 0}
      <span class="sep">·</span>
      <span class="warn">偏低 {aggregate.low_count}</span>
    {/if}
    {#if lowest}
      <span class="sep">·</span>
      <span>最低 <b class="min">{lowest.text}</b></span>
      <span class="src">{lowest.instance}{lowest.window ? ` ${lowest.window}` : ""}</span>
    {/if}
    {#if aggregate.next_reset_ms}
      <span class="sep">·</span>
      <span class="muted">重置 {formatClock(aggregate.next_reset_ms)}</span>
    {/if}
    {#if paused}
      <span class="sep">·</span>
      <span class="warn">已暂停</span>
    {/if}
    {#if retryLabel}
      <span class="sep">·</span>
      <span class="danger">{retryLabel}</span>
    {/if}
    <span class="chev"><Icon name={open ? "chevron-up" : "chevron-down"} size={12} /></span>
  </span>
  {#if open}
    <span class="grid" data-testid="aggregate-grid">
      <span class="stat"><span class="k">实例</span><b>{aggregate.instance_count}</b></span>
      <span class="stat"><span class="k">可见</span><b>{aggregate.visible_count}</b></span>
      <span class="stat"><span class="k">窗口</span><b>{aggregate.window_count}</b></span>
      <span class="stat"><span class="k">不可得</span><b>{aggregate.unavailable_count}</b></span>
      <span class="stat"><span class="k">偏低</span><b class="warn">{aggregate.low_count}</b></span>
      <span class="stat"><span class="k">危险</span><b class="danger">{aggregate.danger_count}</b></span>
      <span class="stat"><span class="k">用尽</span><b class="danger">{aggregate.exhausted_count}</b></span>
      <span class="stat"><span class="k">下次重置</span><b>{aggregate.next_reset_ms ? formatClock(aggregate.next_reset_ms) : "—"}</b></span>
    </span>
    <span class="minrow">
      最低剩余 {lowest ? lowest.text : "—"} · {lowest ? `${lowest.instance}${lowest.window ? ` ${lowest.window}` : ""}` : "—"}
    </span>
  {/if}
</button>

<style>
  .band {
    appearance: none;
    border: 0.5px solid var(--hairline);
    background: var(--card);
    border-radius: 10px;
    padding: 0 9px;
    display: flex;
    flex-direction: column;
    align-items: stretch;
    font: inherit;
    color: var(--ink-2);
    cursor: pointer;
    text-align: left;
    min-width: 0;
  }

  .band.open {
    background: var(--card);
    padding-bottom: 4px;
  }

  .band:focus-visible {
    outline: 2px solid color-mix(in srgb, var(--accent) 55%, transparent);
    outline-offset: 1px;
  }

  .line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 2px 4px;
    min-height: 24px;
    padding: 3px 0;
    font-size: 11px;
    line-height: 1.35;
    min-width: 0;
  }

  .line > span { flex: 0 0 auto; white-space: nowrap; }

  .strong { font-weight: 650; color: var(--ink); }
  .min { font-family: var(--font-num); font-variant-numeric: tabular-nums; font-weight: 650; }
  .sep { color: var(--ink-3); opacity: 0.7; }
  .muted { color: var(--ink-3); }
  .danger { color: var(--danger); }
  .warn { color: var(--warning); }
  .k { color: var(--ink-3); }

  .src {
    color: var(--ink-3);
    min-width: 0;
    white-space: normal !important;
  }

  .chev {
    margin-left: auto;
    display: inline-flex;
    color: var(--ink-3);
    padding-left: 4px;
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 3px 8px;
    padding: 4px 0 3px;
    border-top: 0.5px dashed var(--hairline);
  }

  .stat {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 4px;
    font-size: 11px;
    min-width: 0;
  }

  .stat b {
    font-family: var(--font-num);
    font-size: 11.5px;
    font-weight: 650;
    font-variant-numeric: tabular-nums;
    color: var(--ink);
  }

  .minrow {
    font-size: 11px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
    padding-top: 1px;
  }
</style>
