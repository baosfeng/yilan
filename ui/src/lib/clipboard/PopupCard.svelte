<script lang="ts">
  import type { ClipItem } from "./types";
  import { thumbnailSrc } from "./api";
  import { previewSegments } from "./preview";
  import {
    appKey,
    appLetter,
    cardKind,
    dimsText,
    fileName,
    fileSub,
    highlightRanges,
    metaText,
    queryTerms,
    sourceName,
    typeLabel,
  } from "./popup";

  let {
    item,
    selected = false,
    multiIndex = -1,
    index = 0,
    query = "",
    quickPaste = true,
    onSelect,
    onPaste,
    onFav,
    onActions,
  }: {
    item: ClipItem;
    selected?: boolean;
    multiIndex?: number;
    index?: number;
    query?: string;
    /// 快贴开关（设置 clipboard.quickPasteEnabled）关闭时不渲染 ⌘1–9 角标。
    quickPaste?: boolean;
    onSelect: (item: ClipItem, event: MouseEvent) => void;
    onPaste: (item: ClipItem) => void;
    onFav: (item: ClipItem) => void;
    onActions: (item: ClipItem, event: MouseEvent) => void;
  } = $props();

  const kind = $derived(cardKind(item));
  const app = $derived(appKey(item));
  const source = $derived(sourceName(item));
  const previewText = $derived(item.preview || item.text || "");
  const ranges = $derived(item.ranges?.length ? item.ranges : highlightRanges(previewText, queryTerms(query)));
  const segments = $derived(previewSegments(previewText, ranges, false));
  const thumb = $derived(thumbnailSrc(item.thumb_path ?? item.image_path));
  const site = $derived.by(() => {
    if (item.link?.site) return item.link.site;
    try {
      return new URL(item.link?.url ?? item.text ?? previewText).hostname.replace(/^www\./, "");
    } catch {
      return "—";
    }
  });
  const linkTitle = $derived(item.link?.title || previewText || "—");
  const linkUrl = $derived(item.text || item.link?.url || previewText);
</script>

<div
  class="clip-card clip-card--{app}"
  class:is-selected={selected}
  class:is-multi={multiIndex >= 0}
  role="option"
  id="clip-card-{item.id}"
  data-id={item.id}
  aria-selected={selected}
  aria-label={`${source} · ${item.name || previewText}`}
  onclick={(event) => onSelect(item, event)}
  ondblclick={(event) => { event.stopPropagation(); onPaste(item); }}
  oncontextmenu={(event) => { event.preventDefault(); onActions(item, event); }}
>
  {#if multiIndex >= 0}<span class="clip-checknum" aria-hidden="true">{multiIndex + 1}</span>{/if}
  <button
    type="button"
    class="clip-fav"
    class:is-on={item.is_pinned}
    aria-pressed={item.is_pinned}
    aria-label={item.is_pinned ? "取消收藏" : "收藏"}
    title={item.is_pinned ? "取消收藏 ⌘D" : "收藏 ⌘D"}
    onclick={(event) => { event.stopPropagation(); onFav(item); }}
  ><svg viewBox="0 0 16 16" aria-hidden="true"><path d="M8 2.2 9.9 6l4.1.6-3 2.9.7 4.1L8 11.6l-3.7 2 .7-4.1-3-2.9L6.1 6z"/></svg></button>
  <div class="clip-card-head">
    <span class="clip-appic clip-appic--{app}">{appLetter(item)}</span>
    <span class="clip-src" title={source}>{source}</span>
  </div>
  <div class="clip-card-body">
    {#if item.name}<div class="clip-name">{item.name}</div>{/if}
    {#if kind === "secret"}
      <div class="clip-secretbox">
        <span class="clip-secretmask"><svg viewBox="0 0 16 16" aria-hidden="true"><rect x="3.2" y="7" width="9.6" height="6.6" rx="1.6"/><path d="M5.4 7V5.4a2.6 2.6 0 0 1 5.2 0V7"/></svg><span>•••••• 已隐藏</span></span>
        <span class="clip-secret-hint">敏感内容 · 空格查看</span>
      </div>
    {:else if kind === "link"}
      <div class="clip-prev-link">
        <div class="clip-link-site" title={site}><span class="clip-link-fav">{(site || "?").charAt(0).toUpperCase()}</span><span title={site}>{site}</span></div>
        <div class="clip-link-title" class:is-clamp1={!!item.name}>{linkTitle}</div>
        <div class="clip-link-url">{linkUrl}</div>
      </div>
    {:else if kind === "image"}
      <div class="clip-thumb">
        {#if thumb}<img class="clip-thumb-img" src={thumb} alt={item.name || "图片"} />{:else}<span class="clip-thumb-label">图片</span>{/if}
        {#if dimsText(item)}<span class="clip-dimchip">{dimsText(item)}</span>{/if}
      </div>
    {:else if kind === "file"}
      <div class="clip-filebox">
        <span class="clip-fileicon"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 3h8l4 4v14H6z"/><path d="M14 3v4h4"/></svg></span>
        <span class="clip-filename">{fileName(item)}</span>
        {#if fileSub(item)}<span class="clip-file-sub">{fileSub(item)}</span>{/if}
      </div>
    {:else}
      <p class="clip-prev-text" class:is-mono={kind === "code"} class:is-clamp2={!!item.name}>{#each segments as segment}{#if segment.mark}<mark>{segment.text}</mark>{:else}{segment.text}{/if}{/each}</p>
    {/if}
  </div>
  <div class="clip-card-foot">
    <span class="clip-meta">{metaText(item)}</span>
    <span class="clip-ctype">{typeLabel(item)}</span>
    {#if quickPaste && index < 9}<span class="clip-num">⌘{index + 1}</span>{/if}
  </div>
</div>
