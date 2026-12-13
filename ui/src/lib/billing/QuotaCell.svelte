<script lang="ts">
  /// 额度格：1–3 列共用。大号等宽百分比 + 进度条 + 重置行；三列时角标独占一行（契约） 。
  import type { WindowView } from "./types";
  import { barWidth, formatQuotaPercent, resetLine } from "./format";

  let { window: item, compact = false, note = "" }: { window: WindowView; compact?: boolean; note?: string } = $props();

  const percent = $derived(formatQuotaPercent(item.remaining));
  const reset = $derived(note || resetLine(item.resets_at_ms));
  /// 不可得（null）不画填充；0 才是用尽。颜色口径与契约一致。
  const tone = $derived.by(() => {
    if (item.remaining == null) return "unavailable";
    if (item.remaining <= 0 || item.badge === "已限流") return "danger";
    if (item.remaining < 0.2) return "danger";
    if (item.remaining < 0.5) return "warn";
    return "normal";
  });
  const badge = $derived(item.badge ?? "");
</script>

<div class="cell" data-testid="quota-cell" data-level={tone}>
  <div class="line">
    <b class="num">{percent}</b>
    <span class="label" title={item.title}>{item.title}</span>
  </div>
  <div class="track" class:empty={item.remaining == null}>
    {#if item.remaining != null}
      <i style={`width:${barWidth(item.remaining)}`}></i>
    {/if}
  </div>
  {#if compact}
    <div class="badge">{badge || "\u00A0"}</div>
    <div class="reset">{reset}</div>
  {:else}
    <div class="reset">{badge ? `${badge} · ` : ""}{reset}</div>
  {/if}
</div>

<style>
  .cell {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .line {
    display: flex;
    align-items: baseline;
    gap: 4px;
    min-width: 0;
    min-height: 20px;
  }

  .num {
    font-family: ui-monospace, "SF Mono", Menlo, monospace;
    font-size: 16px;
    font-weight: 650;
    letter-spacing: -0.02em;
    font-variant-numeric: tabular-nums;
    line-height: 1.15;
    color: var(--ink);
  }

  [data-level="danger"] .num { color: var(--red); }
  [data-level="warn"] .num { color: var(--amber); }
  [data-level="unavailable"] .num { color: var(--ink-3); }

  .label {
    font-size: 9.5px;
    color: var(--ink-3);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
  }

  .track {
    height: 3px;
    border-radius: 2px;
    background: color-mix(in srgb, var(--ink) 9%, transparent);
    overflow: hidden;
  }

  .track i {
    display: block;
    height: 100%;
    border-radius: 2px;
    background: var(--blue);
  }

  [data-level="warn"] .track i { background: var(--amber); }
  [data-level="danger"] .track i { background: var(--red); }

  .badge {
    font-size: 8.5px;
    line-height: 1.2;
    color: var(--red);
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .reset {
    font-size: 8.5px;
    line-height: 1.35;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
