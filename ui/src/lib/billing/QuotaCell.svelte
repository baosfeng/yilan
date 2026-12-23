<script lang="ts">
  /// 额度格（原型 ph-b-cell）：1–3 列共用。大号等宽百分比 + 进度条 + 均匀线 / 角标 / 重置行。
  import type { WindowView } from "./types";
  import type { Pace } from "./pace";
  import { barWidth, formatQuotaPercent, resetLine, windowUsageText } from "./format";
  import { paceArrow, paceForWindow, paceLabel, paceTitle } from "./pace";

  let {
    window: item,
    compact = false,
    detail = "",
    pace = undefined,
    nowMs = Date.now(),
    hidePaceText = false,
    note = "",
    anchorId = undefined,
    numAnchorId = undefined,
  }: {
    window: WindowView;
    compact?: boolean;
    /** 合并卡的汇总行（已用 / 最低剩余 / 贡献账号数）；普通卡不传。 */
    detail?: string;
    /** 合并卡传加权均匀线；不传则用窗口的 resets/duration/remaining 现场计算。 */
    pace?: Pace | null;
    nowMs?: number;
    /** 合并卡收起格不重复展示节奏文字（进度条上的均匀线仍显示）。 */
    hidePaceText?: boolean;
    /** 覆盖重置行文案（加载占位 / 查询失败）。 */
    note?: string;
    anchorId?: string;
    /** 原型锚点落在数字上的格子（如 bl-claude-win5h）。 */
    numAnchorId?: string;
  } = $props();

  const percent = $derived(formatQuotaPercent(item.remaining));
  const activePace = $derived(pace !== undefined ? pace : paceForWindow(item, nowMs));
  const activeTitle = $derived(paceTitle(activePace));
  const usageText = $derived(windowUsageText(item));
  /// 不可得（null）不画填充；0 才是用尽。颜色口径与契约一致。
  const tone = $derived.by(() => {
    if (item.remaining == null) return "unavailable";
    if (item.remaining <= 0 || item.badge === "已限流") return "danger";
    if (item.remaining < 0.2) return "danger";
    if (item.remaining < 0.5) return "warn";
    return "normal";
  });
  const badge = $derived(item.badge ?? "");
  const paceText = $derived(compact ? paceArrow(activePace) : paceLabel(activePace));
  const reset = $derived(note || resetLine(item.resets_at_ms, nowMs));
  /// 有金额 / credits 明细时优先展示已用，不塞节奏文字；无重置周期的窗口补「无重置周期」。
  const usedLine = $derived(usageText ? `${usageText}${item.resets_at_ms == null ? ` · ${reset}` : ""}` : "");
</script>

<div class="ph-b-cell" data-level={tone} data-testid="quota-cell" data-od-id={anchorId}>
  <div class="ph-b-cline">
    <span class="ph-b-label" title={item.title}>{item.title}</span>
    <b class="ph-b-num" data-od-id={numAnchorId}>{percent}</b>
  </div>
  <div class="ph-b-track">
    {#if item.remaining != null}
      <i class="fill" style={`width:${barWidth(item.remaining)}`}></i>
    {/if}
    {#if activePace}
      <span
        class="pace-mark"
        data-testid="pace-mark"
        data-state={activePace.state}
        style={`left:${(activePace.expected_remaining * 100).toFixed(1)}%`}
        title={activeTitle}
      ></span>
    {/if}
  </div>
  <div class="ph-b-reset" title={activePace && !usageText ? activeTitle : undefined}>
    {#if badge}
      <span class="ph-b-badge">{badge}</span><span class="sep">·</span>{#if usageText}{usedLine}{:else}{reset}{/if}
    {:else if usedLine}
      {usedLine}
    {:else if paceText && !hidePaceText}
      <span class="pace" class:ahead={activePace?.state === "ahead"}>{paceText}</span><span class="sep">·</span>{reset}
    {:else}
      {reset}
    {/if}
  </div>
  {#if detail}
    <div class="ph-b-detail-inline" data-testid="merged-window-detail" title={detail}>{detail}</div>
  {/if}
</div>
