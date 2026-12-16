<script lang="ts">
  import Card from "../Card.svelte";
  import type { ClipItem, ClipKind } from "./types";
  import { formatRelativeTime } from "../format";
  import { thumbnailSrc } from "./api";

  let {
    item,
    selected = false,
    onclick,
  }: { item: ClipItem; selected?: boolean; onclick: () => void } = $props();

  const KIND_LABEL: Record<ClipKind, string> = { text: "文本", image: "图片", file: "文件" };
  const ACCENT: Record<ClipKind, "blue" | "violet" | "amber"> = {
    text: "blue",
    image: "violet",
    file: "amber",
  };

  const ICONS: Record<ClipKind, string> = {
    text: `<svg viewBox="0 0 12 12" width="12" height="12" aria-hidden="true"><path d="M2 3h8M2 6h8M2 9h5" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/></svg>`,
    image: `<svg viewBox="0 0 12 12" width="12" height="12" aria-hidden="true"><rect x="1.4" y="1.9" width="9.2" height="8.2" rx="1.4" fill="none" stroke="currentColor" stroke-width="1.2"/><circle cx="4.3" cy="4.7" r="0.9" fill="currentColor"/><path d="M2.2 8.7 4.7 6.5 6.5 8.1 8.2 6.7l2 1.9" fill="none" stroke="currentColor" stroke-width="1.1" stroke-linecap="round" stroke-linejoin="round"/></svg>`,
    file: `<svg viewBox="0 0 12 12" width="12" height="12" aria-hidden="true"><path d="M3 1.6h4L9.4 4v6.4H3z" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"/><path d="M6.8 1.8v2.4h2.4" fill="none" stroke="currentColor" stroke-width="1.1" stroke-linejoin="round"/></svg>`,
  };

  /// 来源缺失显示「—」：不隐藏整块，也不拿类型名冒充满来源（类型由左侧图形与详情区交代）。
  const source = $derived(item.source_app_name?.trim() || "—");
  const thumb = $derived(thumbnailSrc(item.thumb_path));
  let thumbFailed = $state(false);

  const label = $derived(
    `${KIND_LABEL[item.kind]}，${item.preview}，${source}，${formatRelativeTime(item.created_at)}`,
  );
</script>

<Card title={source} accent={ACCENT[item.kind]} {selected} {onclick} ariaLabel={label}>
  {#snippet right()}
    {#if item.stack_position}
      <span class="badge stack" title={`粘贴栈第 ${item.stack_position} 位`}>栈{item.stack_position}</span>
    {/if}
    {#if item.is_pinned}<span class="badge pin" title="已收藏" aria-label="已收藏">★</span>{/if}
    <span class="time">{formatRelativeTime(item.created_at)}</span>
  {/snippet}

  <div class="row">
    {#if item.kind === "image" && thumb && !thumbFailed}
      <img class="mini" src={thumb} alt="" loading="lazy" onerror={() => (thumbFailed = true)} />
    {:else}
      <span class="glyph">{@html ICONS[item.kind]}</span>
    {/if}
    <span class="preview" title={item.text ?? item.preview}>{item.preview || "—"}</span>
    {#if item.has_rich}
      <span class="rich" title="保留了 RTF / HTML，粘贴默认带格式（⇧↵ 粘纯文本）">富文本</span>
    {:else if item.rtf_dropped}
      <span class="rich dropped" title="富格式超阈值或无法解码，已降级为纯文本">格式降级</span>
    {/if}
    {#if item.truncated}<span class="trunc" title="正文超过 1 MiB，已截断">截断</span>{/if}
    <span class="hits">×{item.copy_count}</span>
  </div>
</Card>

<style>
  .row {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }

  .preview {
    flex: 1 1 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--ink-2);
    font-size: 11.5px;
    line-height: 16px;
  }

  .glyph {
    flex: 0 0 auto;
    width: 12px;
    height: 12px;
    color: var(--ink-3);
    display: inline-flex;
  }

  .glyph :global(svg) { display: block; }

  .mini {
    flex: 0 0 auto;
    width: 24px;
    height: 17px;
    object-fit: cover;
    border-radius: 4px;
    border: 1px solid var(--line);
    background: rgba(15, 23, 42, 0.04);
  }

  .hits {
    flex: 0 0 auto;
    font-size: 10px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }

  .trunc {
    flex: 0 0 auto;
    font-size: 9px;
    color: var(--ink-3);
    border: 1px solid var(--line);
    border-radius: 4px;
    padding: 0 3px;
  }

  /* 富文本标记要在列表里一眼看到，不能只靠详情区。 */
  .rich {
    flex: 0 0 auto;
    font-size: 9px;
    line-height: 13px;
    padding: 0 4px;
    border-radius: 4px;
    color: color-mix(in srgb, var(--blue) 78%, var(--ink));
    background: color-mix(in srgb, var(--blue) 12%, transparent);
    white-space: nowrap;
  }

  .rich.dropped {
    color: var(--ink-3);
    background: rgba(15, 23, 42, 0.06);
  }

  .time { font-size: 10px; color: var(--ink-3); white-space: nowrap; }

  .badge {
    font-size: 9px;
    line-height: 14px;
    padding: 0 4px;
    border-radius: 4px;
    white-space: nowrap;
  }

  .badge.stack {
    color: color-mix(in srgb, var(--amber) 76%, var(--ink));
    background: color-mix(in srgb, var(--amber) 14%, transparent);
  }

  .badge.pin { color: var(--amber); font-size: 10px; padding: 0 1px; }
</style>
