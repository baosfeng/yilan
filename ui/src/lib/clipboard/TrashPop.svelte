<script lang="ts">
  import type { ClipItem } from "./types";
  import { appKey, appLetter, cardKind, sourceName, typeLabel } from "./popup";

  let {
    items,
    loading = false,
    busy = false,
    onRestore,
    onClearAll,
    onClose,
    aid = () => undefined,
  }: {
    items: ClipItem[];
    loading?: boolean;
    busy?: boolean;
    onRestore: (ids: string[]) => void;
    onClearAll: () => void;
    onClose: () => void;
    aid?: (name: string) => string | undefined;
  } = $props();

  let confirming = $state(false);

  $effect(() => {
    if (items.length === 0) confirming = false;
  });

  function bodyOf(item: ClipItem): string {
    if (item.secret) return "•••••• 已隐藏";
    if (item.kind === "image") return item.preview || "图片";
    if (cardKind(item) === "link") return item.link?.title || item.preview || item.text || "—";
    return item.preview || item.text || "—";
  }

  function confirmClear() {
    if (items.length === 0 || busy) return;
    confirming = false;
    onClearAll();
  }
</script>

<div class="clip-pop clip-pop--trash clip-s-trash" role="dialog" aria-label="最近删除" data-od-id={aid("pop")}>
  <div class="clip-pop-head" data-od-id={aid("pop-head")}>
    <div>
      <h2 class="clip-pop-title"><svg viewBox="0 0 16 16" aria-hidden="true"><path d="M3 4.4h10M6.2 4.4V3.2h3.6v1.2M4.4 4.4l.6 8.4h6l.6-8.4"/><path d="M6.8 7.2v3.2M9.2 7.2v3.2"/></svg>最近删除</h2>
      <p class="clip-pop-sub">删除的条目保留 7 天，到期自动清除；恢复后回到原位与所属集合。</p>
    </div>
    <div class="clip-s-tr-actions">
      <button type="button" class="clip-btn clip-btn--sm clip-btn--danger" disabled={busy || items.length === 0} onclick={() => (confirming = true)}>清空最近删除</button>
      <button type="button" class="clip-pop-close" aria-label="关闭最近删除" onclick={onClose}>×</button>
    </div>
  </div>
  <div class="clip-pop-body" data-od-id={aid("pop-body")}>
    <div class="clip-s-tr-list">
      {#each items as item (item.id)}
        <div class="clip-s-tr-row">
          <span class="clip-appic clip-s-tr-ic clip-appic--{appKey(item)}">{appLetter(item)}</span>
          <div class="clip-s-tr-main">
            <div class="clip-s-tr-meta"><b>{sourceName(item)}</b><span class="dot">·</span><span class="src">{typeLabel(item)}</span></div>
            <p class="clip-s-tr-body" class:is-link={item.kind === "text" && item.text_kind === "url"}>{bodyOf(item)}</p>
            {#if item.name}<p class="clip-s-tr-sub">{item.name}</p>{/if}
          </div>
          <div class="clip-s-tr-side">
            <span class="clip-s-tr-left">保留 7 天</span>
            <button type="button" class="clip-btn clip-btn--sm" disabled={busy} onclick={() => onRestore([item.id])}>恢复</button>
          </div>
        </div>
      {/each}
    </div>
    {#if items.length === 0 && loading}
      <p class="clip-hint">正在读取最近删除…</p>
    {:else if items.length === 0}
      <div class="clip-s-tr-empty">
        <span class="ico"><svg viewBox="0 0 16 16" aria-hidden="true"><path d="M3 4.4h10M6.2 4.4V3.2h3.6v1.2M4.4 4.4l.6 8.4h6l.6-8.4"/></svg></span>
        <h3>最近删除是空的</h3>
        <p>在条内按 Delete 删除的条目会在这里保留 7 天，可随时恢复；恢复后回到原来的位置与所属集合。</p>
        <button type="button" class="clip-btn clip-btn--sm" onclick={onClose}>返回条内（Esc）</button>
      </div>
    {/if}
    <p class="clip-s-tr-footnote"><svg viewBox="0 0 16 16" aria-hidden="true"><circle cx="8" cy="8" r="5.6"/><path d="M8 4.8V8l2.2 1.4"/></svg>剩余天数每天递减；到期自动永久清除。恢复不会改变卡片顺序与当前选中。</p>
  </div>
  <div class="clip-inner-confirm" role="alertdialog" aria-label="清空最近删除确认" hidden={!confirming} data-od-id={aid("inner-confirm")}>
      <div class="clip-inner-card">
        <h3>清空最近删除？</h3>
        <p><b>{items.length} 条</b>内容将被永久删除，无法再恢复。当前历史与收藏不受影响。</p>
        <div class="clip-inner-actions">
          <button type="button" class="clip-btn clip-btn--sm" onclick={() => (confirming = false)}>取消</button>
          <button type="button" class="clip-btn clip-btn--sm clip-btn--danger-solid" disabled={busy} onclick={confirmClear}>永久删除 {items.length} 条</button>
        </div>
      </div>
    </div>
</div>
