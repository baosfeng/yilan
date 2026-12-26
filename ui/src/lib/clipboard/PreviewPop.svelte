<script lang="ts">
  import type { ClipItem } from "./types";
  import { thumbnailSrc } from "./api";
  import { previewSegments } from "./preview";
  import {
    cardKind,
    dimsText,
    filePaths,
    fileName,
    fileSub,
    formatBytes,
    formatRelativeTime,
    highlightRanges,
    metaText,
    queryTerms,
    sourceName,
    typeLabel,
  } from "./popup";

  let {
    item,
    revealed = null,
    query = "",
    onClose,
    onToggleFav,
    onCopy,
    onPaste,
    onToggleReveal,
    onCopyOcr,
    aid = () => undefined,
  }: {
    item: ClipItem;
    revealed?: ClipItem | null;
    query?: string;
    onClose: () => void;
    onToggleFav: () => void;
    onCopy: () => void;
    onPaste: () => void;
    onToggleReveal: () => void;
    onCopyOcr: () => void;
    aid?: (name: string) => string | undefined;
  } = $props();

  const kind = $derived(cardKind(item));
  const KIND_LABEL: Record<string, string> = { text: "文本", code: "代码", link: "链接", image: "图片", file: "文件", secret: "敏感" };
  const title = $derived(item.name || KIND_LABEL[kind] || "条目");
  const terms = $derived(queryTerms(query));
  const time = $derived(formatRelativeTime(item.created_at));
  const thumb = $derived(thumbnailSrc(item.thumb_path ?? item.image_path));
  const secretShown = $derived(!!revealed && revealed.id === item.id);
  const secretText = $derived(revealed?.text ?? revealed?.preview ?? "");
  const fullText = $derived(item.text ?? item.preview ?? "");
  const textRanges = $derived(item.ranges?.length ? item.ranges : highlightRanges(fullText, terms));
  const textSegments = $derived(previewSegments(fullText, textRanges, false));
  const paths = $derived(filePaths(item));
  const site = $derived.by(() => {
    try {
      return new URL(item.text ?? item.link?.url ?? item.preview ?? "").hostname.replace(/^www\./, "");
    } catch {
      return item.link?.site || hostOf(item.link?.url ?? item.text ?? item.preview ?? "");
    }
  });
  const linkTitle = $derived(item.link?.title || item.preview || item.text || "—");
  const url = $derived(item.text || item.link?.url || item.preview || "");

  function hostOf(value: string): string {
    try {
      return new URL(value).hostname.replace(/^www\./, "");
    } catch {
      return "—";
    }
  }
</script>

<div class="clip-pop clip-pop--preview" role="dialog" aria-label="预览" tabindex="-1" data-od-id={aid("pop")}>
  <div class="clip-pop-head" data-od-id={aid("pop-head")}>
    <h2 class="clip-pop-title"><svg viewBox="0 0 16 16" aria-hidden="true"><rect x="2" y="2.6" width="12" height="10.8" rx="2"/><path d="M2 6h12"/></svg>预览 · {title}</h2>
    <span class="clip-pv-headright"><kbd>空格</kbd><span>关闭</span><button type="button" class="clip-pop-close" aria-label="关闭预览" onclick={onClose}>×</button></span>
  </div>
  <div class="clip-pop-body" data-od-id={aid("pop-body")}>
    <div class="clip-pv-meta">
      <span>{sourceName(item)}</span><span class="sep">·</span><span>{time}</span><span class="sep">·</span><span>复制 {item.copy_count} 次</span><span class="clip-pv-tag">{typeLabel(item)}</span>
    </div>
    {#if kind === "image"}
      {#if thumb}
        <div class="clip-pv-img has-img"><img src={thumb} alt={item.name || "图片预览"} /></div>
      {:else}
        <div class="clip-pv-img">图片 {dimsText(item)}<small>{item.preview} · {formatBytes(item.size_bytes)}</small></div>
      {/if}
      {#if item.ocr_text}
        <div class="clip-pv-ocr">
          <div class="clip-pv-ocr-head"><span>图片文字（OCR）</span><button type="button" class="clip-btn clip-btn--sm" onclick={onCopyOcr}>复制文字</button></div>
          <pre>{item.ocr_text}</pre>
        </div>
      {/if}
    {:else if kind === "link"}
      <div class="clip-pv-link">
        <div class="site"><span class="clip-link-fav">{(site || "?").charAt(0).toUpperCase()}</span><span>{site}</span></div>
        <div class="title">{linkTitle}</div>
        <div class="url">{url}</div>
      </div>
    {:else if kind === "secret"}
      <div class="clip-pv-secret">
        {#if secretShown}
          <div class="mask"><svg viewBox="0 0 16 16" aria-hidden="true"><rect x="3.2" y="7" width="9.6" height="6.6" rx="1.6"/><path d="M5.4 7V5.4a2.6 2.6 0 0 1 5.2 0V7"/></svg><span class="real">{secretText}</span></div>
          <div class="hint">30 秒后自动回到掩码；复制 / 粘贴仍是原文。</div>
        {:else}
          <div class="mask"><svg viewBox="0 0 16 16" aria-hidden="true"><rect x="3.2" y="7" width="9.6" height="6.6" rx="1.6"/><path d="M5.4 7V5.4a2.6 2.6 0 0 1 5.2 0V7"/></svg><span>•••••• 已隐藏</span></div>
          <div class="hint">默认打码 · 点右下角「显示 30 秒」查看原文</div>
        {/if}
      </div>
    {:else if kind === "file"}
      <div class="clip-pv-file">
        <span class="bigico"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 3h8l4 4v14H6z"/><path d="M14 3v4h4"/></svg></span>
        <div>
          <div class="fname">{fileName(item)}</div>
          <div class="fmeta">{fileSub(item) || metaText(item)}</div>
          <ul class="clip-pv-paths">{#each paths as path}<li>{path}</li>{/each}</ul>
        </div>
      </div>
    {:else}
      <pre class="clip-pv-text" class:is-mono={kind === "code"}>{#each textSegments as segment}{#if segment.mark}<mark>{segment.text}</mark>{:else}{segment.text}{/if}{/each}</pre>
    {/if}
  </div>
  <div class="clip-pop-foot" data-od-id={aid("pop-foot")}>
    <span class="clip-footnote">复制 {item.copy_count} 次 · {time}</span><span class="clip-spring"></span>
    {#if kind === "secret"}<button type="button" class="clip-btn clip-btn--sm" onclick={onToggleReveal}>{secretShown ? "隐藏" : "显示 30 秒"}</button>{/if}
    <button type="button" class="clip-btn clip-btn--sm" aria-pressed={item.is_pinned} onclick={onToggleFav} data-od-id={aid("pv-fav")}>{item.is_pinned ? "取消收藏" : "收藏"}</button>
    <button type="button" class="clip-btn clip-btn--sm" onclick={onCopy} data-od-id={aid("pv-copy")}>仅复制</button>
    <button type="button" class="clip-btn clip-btn--sm clip-btn--primary" onclick={onPaste} data-od-id={aid("pv-paste")}>粘贴 ↵</button>
  </div>
</div>
