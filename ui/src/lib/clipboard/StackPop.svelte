<script lang="ts">
  import type { ClipItem } from "./types";
  import { cardKind, sourceName, typeLabel } from "./popup";

  let {
    queue,
    itemsById,
    busy = false,
    onPasteOne,
    onRemove,
    onClear,
    onPasteNext,
    onPasteAll,
    onClose,
    aid = () => undefined,
  }: {
    queue: string[];
    itemsById: Record<string, ClipItem>;
    busy?: boolean;
    onPasteOne: (id: string) => void;
    onRemove: (id: string) => void;
    onClear: () => void;
    onPasteNext: () => void;
    onPasteAll: () => void;
    onClose: () => void;
    aid?: (name: string) => string | undefined;
  } = $props();

  function previewOf(item: ClipItem): string {
    if (item.secret) return "•••••• 已隐藏";
    if (cardKind(item) === "link") return item.link?.title || item.preview || item.text || "—";
    return item.preview || item.text || "—";
  }
</script>

<div class="clip-pop clip-pop--stack" role="dialog" aria-label="Paste Stack 顺序粘贴" data-od-id={aid("pop")}>
  <div class="clip-pop-head" data-od-id={aid("pop-head")}>
    <div><h2 class="clip-pop-title">Paste Stack · 顺序粘贴</h2><p class="clip-pop-sub">⌘V 逐条粘贴 · ⌥⌘↵ 一次粘贴完 · ⌘ 点击卡片或 ⇧←→ 调整队列</p></div>
    <button type="button" class="clip-pop-close" aria-label="关闭粘贴栈" onclick={onClose}>×</button>
  </div>
  <div class="clip-pop-body" data-od-id={aid("pop-body")}>
    <div class="clip-stack-list">
      {#each queue as id, index (id)}
        {@const item = itemsById[id]}
        {#if item}
          <div class="clip-stack-item" class:is-head={index === 0}>
            <span class="clip-stack-no">{index + 1}</span>
            <div class="clip-stack-main">
              <div class="clip-stack-meta"><b>{sourceName(item)}</b><span>·</span><span>{typeLabel(item)}</span>{#if index === 0}<span class="clip-ctype">队首</span>{/if}</div>
              <div class="clip-stack-prev">{previewOf(item)}</div>
            </div>
            <div class="clip-stack-actions">
              <button type="button" class="clip-btn clip-btn--sm" class:clip-btn--primary={index === 0} disabled={busy} onclick={() => onPasteOne(id)}>粘贴</button>
              <button type="button" class="clip-coll-x" aria-label={`移出队列 ${sourceName(item)}`} onclick={() => onRemove(id)}>×</button>
            </div>
          </div>
        {/if}
      {/each}
    </div>
    {#if queue.length === 0}<p class="clip-empty-note">队列已清空 · 用 ⌘ 点击卡片或 ⇧←→ 重新加入</p>{/if}
  </div>
  <div class="clip-pop-foot" data-od-id={aid("pop-foot")}>
    <span class="clip-pop-sub">{queue.length ? `队首 1 / ${queue.length} · 剩余 ${queue.length - 1} 条` : "队列为空 · 0 条"}</span><span class="clip-spring"></span>
    <button type="button" class="clip-btn clip-btn--sm" disabled={busy || queue.length === 0} onclick={onClear}>清空</button>
    <button type="button" class="clip-btn clip-btn--sm" disabled={busy || queue.length === 0} onclick={onPasteNext}>逐条粘贴 ⌘V</button>
    <button type="button" class="clip-btn clip-btn--sm clip-btn--primary" disabled={busy || queue.length === 0} onclick={onPasteAll}>一次粘贴 ⌥⌘↵</button>
  </div>
</div>
