<script lang="ts">
  /// 额度格：1–3 列共用。大号等宽百分比 + 进度条 + 重置行；三列时角标独占一行（契约） 。
  import type { WindowView } from "./types";
  import type { Pace } from "./pace";
  import { barWidth, formatQuotaPercent, resetLine } from "./format";
  import { paceForWindow, paceShort, paceTitle } from "./pace";

  let {
    window: item,
    compact = false,
    note = "",
    detail = "",
    pace = undefined,
    nowMs = Date.now(),
  }: {
    window: WindowView;
    compact?: boolean;
    note?: string;
    /** 合并卡的汇总行（已用 / 最低剩余 / 贡献账号数）；普通卡不传。 */
    detail?: string;
    /** 合并卡传加权均匀线；不传则用窗口的 resets/duration/remaining 现场计算。 */
    pace?: Pace | null;
    nowMs?: number;
  } = $props();

  const percent = $derived(formatQuotaPercent(item.remaining));
  const activePace = $derived(pace !== undefined ? pace : paceForWindow(item, nowMs));
  const activePaceTitle = $derived(paceTitle(activePace));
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
    <span class="label" title={item.title}>{item.title}</span>
    <b class="num">{percent}</b>
  </div>
  <div class="track" class:empty={item.remaining == null}>
    {#if item.remaining != null}
      <i class="fill" style={`width:${barWidth(item.remaining)}`}></i>
    {/if}
    {#if activePace}
      <span
        class="pace-mark"
        data-testid="pace-mark"
        data-state={activePace.state}
        style={`left:${(activePace.expected_remaining * 100).toFixed(1)}%`}
        title={activePaceTitle}
      ></span>
    {/if}
  </div>
  {#if compact}
    <div class="badge">{badge || "\u00A0"}</div>
    <div class="reset">
      {#if activePace}<span class="pace" data-state={activePace.state} title={activePaceTitle}>{paceShort(activePace)}</span><span class="sep">·</span>{/if}{reset}
    </div>
  {:else}
    <div class="reset">
      {#if activePace}<span class="pace" data-state={activePace.state} title={activePaceTitle}>{paceShort(activePace)}</span><span class="sep">·</span>{/if}{badge ? `${badge} · ` : ""}{reset}
    </div>
  {/if}
  {#if detail}
    <div class="detail" data-testid="merged-window-detail" title={detail}>{detail}</div>
  {/if}
</div>

<style>
  .cell {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .line {
    display: flex;
    align-items: baseline;
    gap: 6px;
    min-width: 0;
    min-height: 20px;
  }

  .num {
    flex: 0 0 auto;
    font-family: var(--font-num);
    font-size: 18px;
    font-weight: 650;
    letter-spacing: -0.02em;
    font-variant-numeric: tabular-nums;
    line-height: 1.1;
    color: var(--ink);
  }

  [data-level="danger"] .num { color: var(--danger); }
  [data-level="warn"] .num { color: var(--warning); }
  [data-level="unavailable"] .num { color: var(--ink-3); }

  .label {
    flex: 1 1 auto;
    font-size: 11.5px;
    line-height: 1.25;
    color: var(--ink-2);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
  }

  .track {
    position: relative;
    height: 4px;
    border-radius: 2px;
    background: var(--track);
    overflow: hidden;
  }

  .track .fill {
    display: block;
    height: 100%;
    border-radius: 2px;
    background: var(--accent);
  }

  [data-level="warn"] .track .fill { background: var(--warning-fill); }
  [data-level="danger"] .track .fill { background: var(--danger-fill); }

  /* 均匀消耗线：按窗口已过时间应剩的位置；2px 竖线叠加在剩余/已用条上。 */
  .track .pace-mark {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 2px;
    margin-left: -1px;
    border-radius: 1px;
    background: color-mix(in srgb, var(--ink) 62%, transparent);
    pointer-events: none;
  }

  .pace {
    font-variant-numeric: tabular-nums;
    font-weight: 600;
    color: var(--ink-3);
  }

  .pace[data-state="ahead"] { color: var(--warning); }
  .pace[data-state="behind"] { color: var(--ink-3); }
  .sep { color: var(--ink-3); opacity: 0.6; padding: 0 1px; }

  .badge {
    font-size: 11px;
    line-height: 1.25;
    color: var(--danger);
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .reset {
    font-size: 11px;
    line-height: 1.3;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .detail {
    font-size: 11px;
    line-height: 1.3;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
