<script lang="ts">
  import type { ClipItem } from "./types";
  import { sourceName, typeLabel } from "./popup";

  let { selected = null, onAction, onClose, aid = () => undefined }: { selected?: ClipItem | null; onAction: (action: string) => void; onClose: () => void; aid?: (name: string) => string | undefined } = $props();

  const heading = $derived(selected ? `快捷动作 · ${sourceName(selected)} ${typeLabel(selected)}` : "快捷动作");

  /// 原型焦点态用 is-focus 类（右键打开时 :focus-visible 不一定命中）；跟随浮层内真实焦点。
  let focused = $state<string | null>(null);

  function onFocusIn(event: FocusEvent) {
    const target = event.target instanceof HTMLElement ? event.target.closest<HTMLElement>(".clip-act-item") : null;
    focused = target?.dataset.act ?? null;
  }

  function onFocusOut(event: FocusEvent) {
    const next = event.relatedTarget instanceof HTMLElement ? event.relatedTarget.closest(".clip-act-item") : null;
    if (!next) focused = null;
  }
</script>

<div class="clip-pop clip-pop--actions" role="menu" aria-label="快捷动作" tabindex="-1" data-od-id={aid("pop")} onfocusin={onFocusIn} onfocusout={onFocusOut}>
  <div class="clip-pop-head" data-od-id={aid("pop-head")}><h2 class="clip-pop-title">{heading}</h2><button type="button" class="clip-pop-close" aria-label="关闭动作菜单" onclick={onClose}>×</button></div>
  <div class="clip-pop-focusbar">焦点在浮层内 · <kbd>Tab</kbd> 循环 · <kbd>Esc</kbd> 只关浮层并还焦点<br>主列表 Enter / 方向键 / Tab 在浮层打开时禁用</div>
  <div class="clip-actlist" data-od-id={aid("actlist")}>
    <button type="button" class="clip-act-item" class:is-focus={focused === "paste"} aria-current={focused === "paste" ? "true" : undefined} role="menuitem" data-act="paste" onclick={() => onAction("paste")}><svg viewBox="0 0 16 16" aria-hidden="true"><path d="M5.4 3.2h5.2"/><rect x="3.4" y="3.8" width="9.2" height="10" rx="1.8"/><path d="M5.8 8h4.4M5.8 10.6h3"/></svg><span>粘贴到光标</span><span class="clip-act-key">↵</span></button>
    <button type="button" class="clip-act-item" class:is-focus={focused === "plain"} aria-current={focused === "plain" ? "true" : undefined} role="menuitem" data-act="plain" onclick={() => onAction("plain")}><svg viewBox="0 0 16 16" aria-hidden="true"><path d="M3 4.2h10M3 8h7.6M3 11.8h5.4"/></svg><span>纯文本粘贴</span><span class="clip-act-key" title="⌥↵ 为别名">⇧↵</span></button>
    <button type="button" class="clip-act-item" class:is-focus={focused === "copy"} aria-current={focused === "copy" ? "true" : undefined} role="menuitem" data-act="copy" onclick={() => onAction("copy")}><svg viewBox="0 0 16 16" aria-hidden="true"><rect x="5.4" y="5.4" width="7.4" height="8" rx="1.6"/><path d="M3.2 10.6V4.2a1.6 1.6 0 0 1 1.6-1.6h5.4"/></svg><span>仅复制</span><span class="clip-act-key">⌘↵</span></button>
    <div class="clip-act-sep"></div>
    <button type="button" class="clip-act-item" class:is-focus={focused === "fav"} aria-current={focused === "fav" ? "true" : undefined} role="menuitem" data-act="fav" onclick={() => onAction("fav")}><svg viewBox="0 0 16 16" aria-hidden="true"><path d="M8 2.2 9.9 6l4.1.6-3 2.9.7 4.1L8 11.6l-3.7 2 .7-4.1-3-2.9L6.1 6z"/></svg><span>{selected?.is_pinned ? "取消收藏" : "收藏"}</span><span class="clip-act-key">⌘D</span></button>
    <button type="button" class="clip-act-item" class:is-focus={focused === "edit"} aria-current={focused === "edit" ? "true" : undefined} role="menuitem" data-act="edit" onclick={() => onAction("edit")}><svg viewBox="0 0 16 16" aria-hidden="true"><path d="M3 13h2.6l7.2-7.2-2.6-2.6L3 10.4z"/><path d="m9.4 4 2.6 2.6"/></svg><span>编辑文本</span><span class="clip-act-key">⌘E</span></button>
    <button type="button" class="clip-act-item" class:is-focus={focused === "rename"} aria-current={focused === "rename" ? "true" : undefined} role="menuitem" data-act="rename" onclick={() => onAction("rename")}><svg viewBox="0 0 16 16" aria-hidden="true"><path d="M3 4.4h10M3 11.6h10M5.2 4.4v7.2M10.8 4.4v7.2"/></svg><span>重命名</span><span class="clip-act-key">⌘R</span></button>
    <button type="button" class="clip-act-item" class:is-focus={focused === "coll"} aria-current={focused === "coll" ? "true" : undefined} role="menuitem" data-act="coll" onclick={() => onAction("coll")}><svg viewBox="0 0 16 16" aria-hidden="true"><path d="M2.6 4.4h3.2l1.4 1.6h6.2v6H2.6z"/></svg><span>加入集合 ▸</span><span class="clip-act-key">整理</span></button>
    <button type="button" class="clip-act-item" class:is-focus={focused === "pin"} aria-current={focused === "pin" ? "true" : undefined} role="menuitem" data-act="pin" onclick={() => onAction("pin")}><svg viewBox="0 0 16 16" aria-hidden="true"><rect x="2.4" y="2.8" width="11.2" height="8" rx="1.6"/><path d="M6 13.4h4M8 10.8v2.6"/></svg><span>贴到屏幕</span></button>
    <button type="button" class="clip-act-item" class:is-focus={focused === "open"} aria-current={focused === "open" ? "true" : undefined} role="menuitem" data-act="open" onclick={() => onAction("open")}><svg viewBox="0 0 16 16" aria-hidden="true"><rect x="2.4" y="2.8" width="11.2" height="10.4" rx="1.8"/><path d="M5.4 6h5.2M5.4 8.6h5.2M5.4 11.2h3"/></svg><span>在主面板中打开</span></button>
    <div class="clip-act-sep"></div>
    <button type="button" class="clip-act-item" class:is-focus={focused === "import"} aria-current={focused === "import" ? "true" : undefined} role="menuitem" data-act="import" onclick={() => onAction("import")}><svg viewBox="0 0 16 16" aria-hidden="true"><path d="M8 2.4v8M4.8 7.4 8 10.6l3.2-3.2M2.8 13.2h10.4"/></svg><span>导入备份…</span></button>
    <button type="button" class="clip-act-item" class:is-focus={focused === "export"} aria-current={focused === "export" ? "true" : undefined} role="menuitem" data-act="export" onclick={() => onAction("export")}><svg viewBox="0 0 16 16" aria-hidden="true"><path d="M8 10.6v-8M4.8 5.6 8 2.4l3.2 3.2M2.8 13.2h10.4"/></svg><span>导出历史…</span></button>
    <button type="button" class="clip-act-item" class:is-focus={focused === "trash"} aria-current={focused === "trash" ? "true" : undefined} role="menuitem" data-act="trash" onclick={() => onAction("trash")}><svg viewBox="0 0 16 16" aria-hidden="true"><path d="M3 4.4h10M6.2 4.4V3.2h3.6v1.2M4.4 4.4l.6 8.4h6l.6-8.4"/></svg><span>最近删除…</span></button>
    <div class="clip-act-sep"></div>
    <button type="button" class="clip-act-item is-danger" class:is-focus={focused === "delete"} aria-current={focused === "delete" ? "true" : undefined} role="menuitem" data-act="delete" onclick={() => onAction("delete")}><svg viewBox="0 0 16 16" aria-hidden="true"><path d="M3 4.6h10M6 4.6V3.2h4v1.4M4.2 4.6l.6 8.4h6.4l.6-8.4"/></svg><span>删除</span><span class="clip-act-key">Delete</span></button>
  </div>
</div>
