<script lang="ts">
  import { untrack } from "svelte";
  import type { ClipItem, ClipKind } from "./types";
  import { formatBytesShort, formatRelativeTime } from "../format";
  import { clipboardThumbnail, thumbnailSrc } from "./api";

  let {
    item,
    canPaste,
    oncopy,
    onpaste,
    onplainpaste,
    onpush,
    ondelete,
  }: {
    item: ClipItem | null;
    canPaste: boolean;
    oncopy: (item: ClipItem) => void;
    onpaste: (item: ClipItem) => void;
    /// 粘贴为纯文本（⇧↵ 的按钮版，M12.4）。
    onplainpaste: (item: ClipItem) => void;
    onpush: (item: ClipItem) => void;
    ondelete: (item: ClipItem) => void;
  } = $props();

  const KIND_LABEL: Record<ClipKind, string> = { text: "文本", image: "图片", file: "文件" };

  let bodyEl: HTMLDivElement | undefined = $state();
  let imageFailed = $state(false);
  let thumb = $state<string | null>(null);
  let thumbSeq = 0;

  /// 切条目时：详情正文滚回顶部、图片失败态复位；thumb_path 缺失再走一次 clipboard_thumbnail。
  $effect(() => {
    const id = item?.id ?? null;
    const seq = ++thumbSeq;
    untrack(() => {
      const current = item;
      imageFailed = false;
      const initial = current ? thumbnailSrc(current.thumb_path) : null;
      thumb = initial;
      if (bodyEl) bodyEl.scrollTop = 0;
      if (current && current.kind === "image" && initial === null) {
        void clipboardThumbnail(current.id)
          .then((path) => {
            if (seq === thumbSeq) thumb = thumbnailSrc(path);
          })
          .catch(() => {});
      }
    });
    void id;
  });

  /// 屏幕阅读器只念一个 group：正文 + 元信息；空态只念空态文案。
  const groupLabel = $derived.by(() => {
    if (!item) return "选中一条查看详情";
    const body = (item.text ?? item.preview).replace(/\s+/g, " ").slice(0, 120);
    const meta = [
      `复制 ${item.copy_count} 次`,
      KIND_LABEL[item.kind],
      formatRelativeTime(item.created_at),
      item.source_app_name,
    ]
      .filter(Boolean)
      .join("，");
    return `详情：${body}。${meta}`;
  });
</script>

<section
  class="detail"
  class:empty={!item}
  data-testid="clip-detail"
  role="group"
  aria-label={groupLabel}
>
  {#if item}
    <div class="meta">
      <span>复制 {item.copy_count} 次</span>
      <span class="sep">·</span>
      <span>{KIND_LABEL[item.kind]}</span>
      <span class="sep">·</span>
      <span>{formatRelativeTime(item.created_at)}</span>
      <span class="sep">·</span>
      <span class="src" title={item.source_bundle_id ?? "拿不到来源 App"}>{item.source_app_name?.trim() || "—"}</span>
      {#if item.stack_position}<span class="tag">栈 {item.stack_position}</span>{/if}
      {#if item.truncated}<span class="tag">已截断</span>{/if}
      {#if item.has_rich}
        <span class="tag rich" title="保留了 RTF / HTML 原文，粘贴默认带格式">富文本</span>
      {/if}
      {#if item.rtf_dropped}
        <span class="tag" title="富格式超阈值或无法解码，已降级为纯文本">格式已降级</span>
      {/if}
    </div>

    <div class="body" bind:this={bodyEl} data-testid="clip-detail-body">
      {#if item.kind === "text"}
        <pre class="text">{item.text ?? item.preview}</pre>
      {:else if item.kind === "image"}
        <div class="image">
          {#if imageFailed}
            <span class="thumb missing">图片加载失败</span>
          {:else if thumb}
            <img class="thumb" src={thumb} alt="图片缩略图" onerror={() => (imageFailed = true)} />
          {:else}
            <span class="thumb missing">缩略图不可用</span>
          {/if}
          <div class="image-meta">
            <strong>{item.image_width ?? "—"} × {item.image_height ?? "—"}{item.size_bytes ? ` · ${formatBytesShort(item.size_bytes)}` : ""}</strong>
            <span class="muted">{item.preview}</span>
          </div>
        </div>
      {:else}
        <ul class="paths">
          {#each (item.text ?? "").split("\n").filter(Boolean) as path, index (path + index)}
            <li>{path}</li>
          {/each}
        </ul>
      {/if}
    </div>

    <div class="actions">
      <button type="button" onclick={() => oncopy(item)}>复制</button>
      <button
        type="button"
        class="primary"
        onclick={() => onpaste(item)}
        title={canPaste ? "粘贴到前台 App" : "需要辅助功能权限，当前仅能复制"}
      >{canPaste ? "粘贴" : "仅复制"}</button>
      <button
        type="button"
        onclick={() => onplainpaste(item)}
        title="⇧↵ 同效：只粘纯文本，丢掉加粗与链接"
        disabled={item.kind !== "text"}
        class:disabled={item.kind !== "text"}
      >纯文本</button>
      <button type="button" onclick={() => onpush(item)}>入栈</button>
      <button type="button" class="danger" onclick={() => ondelete(item)}>删除</button>
    </div>
  {:else}
    <p class="dempty">选中一条查看详情</p>
  {/if}
</section>

<style>
  .detail {
    flex: 0 0 102px;
    height: 102px;
    min-height: 102px;
    display: flex;
    flex-direction: column;
    gap: 3px;
    padding: 5px 14px 6px;
    border-top: 1px solid var(--line);
    background: rgba(255, 255, 255, 0.62);
    overflow: hidden;
  }

  .detail.empty { justify-content: center; }

  .dempty { margin: 0; text-align: center; font-size: 11px; color: var(--ink-3); }

  .meta {
    flex: 0 0 13px;
    height: 13px;
    display: flex;
    align-items: center;
    gap: 5px;
    font-size: 10px;
    color: var(--ink-3);
    white-space: nowrap;
    overflow: hidden;
  }

  .sep { color: rgba(15, 23, 42, 0.2); }

  .src {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .tag {
    margin-left: auto;
    padding: 0 4px;
    border-radius: 4px;
    background: color-mix(in srgb, var(--amber) 14%, transparent);
    color: color-mix(in srgb, var(--amber) 74%, var(--ink));
  }

  .tag + .tag { margin-left: 4px; }

  .tag.rich {
    background: color-mix(in srgb, var(--blue) 12%, transparent);
    color: color-mix(in srgb, var(--blue) 78%, var(--ink));
  }

  .body {
    flex: 1 1 auto;
    min-height: 0;
    overflow-y: auto;
    overflow-x: hidden;
    overscroll-behavior: contain;
  }

  .body::-webkit-scrollbar { width: 3px; }
  .body::-webkit-scrollbar-thumb { border-radius: 3px; background: rgba(15, 23, 42, 0.16); }

  .text {
    margin: 0;
    color: var(--ink-2);
    font: inherit;
    font-size: 11.5px;
    line-height: 1.4;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    user-select: text;
    cursor: text;
  }

  .image { display: flex; align-items: center; gap: 8px; min-width: 0; }

  .thumb {
    flex: 0 0 auto;
    max-width: 96px;
    height: 40px;
    width: auto;
    object-fit: cover;
    border-radius: 5px;
    border: 1px solid var(--line);
    background: rgba(15, 23, 42, 0.04);
  }

  .thumb.missing {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 96px;
    font-size: 9.5px;
    color: var(--ink-3);
    text-align: center;
  }

  .image-meta {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
    font-size: 10.5px;
    color: var(--ink-2);
  }

  .image-meta strong { font-size: 11.5px; font-variant-numeric: tabular-nums; }

  .muted {
    color: var(--ink-3);
    font-size: 10px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .paths {
    margin: 0;
    padding: 0;
    list-style: none;
    font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
    font-size: 10.5px;
    line-height: 1.5;
    color: var(--ink-2);
    user-select: text;
    cursor: text;
  }

  .paths li {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .actions {
    flex: 0 0 auto;
    display: flex;
    justify-content: flex-end;
    gap: 6px;
  }

  .actions button {
    appearance: none;
    border: 1px solid var(--line);
    background: var(--card);
    color: var(--ink-2);
    font: inherit;
    font-size: 10.5px;
    line-height: 18px;
    padding: 0 9px;
    border-radius: 6px;
    cursor: pointer;
    transition: color 0.12s ease, border-color 0.12s ease;
  }

  .actions button:hover {
    color: var(--blue);
    border-color: color-mix(in srgb, var(--blue) 36%, var(--line));
  }

  .actions button:disabled {
    opacity: 0.45;
    cursor: default;
  }

  .actions button:disabled:hover {
    color: var(--ink-2);
    border-color: var(--line);
  }

  .actions button.primary {
    color: var(--blue);
    border-color: color-mix(in srgb, var(--blue) 34%, var(--line));
    font-weight: 600;
  }

  .actions button.danger:hover {
    color: var(--red);
    border-color: color-mix(in srgb, var(--red) 40%, var(--line));
  }

  .actions button:focus-visible {
    outline: 2px solid color-mix(in srgb, var(--blue) 55%, transparent);
    outline-offset: 1px;
  }
</style>
