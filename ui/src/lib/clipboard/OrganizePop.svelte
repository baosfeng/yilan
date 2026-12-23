<script lang="ts">
  import type { ClipCollection, ClipItem, ClipTag } from "./types";
  import { appKey, appLetter, formatRelativeTime, sourceName, typeLabel } from "./popup";
  import { normalizeTag } from "./organize";

  let {
    item,
    allTags,
    collections,
    onClose,
    onSave,
    onCreateCollection,
    onDeleteCollection,
    aid = () => undefined,
  }: {
    item: ClipItem;
    allTags: ClipTag[];
    collections: ClipCollection[];
    onClose: () => void;
    onSave: (tags: string[], collectionIds: number[]) => Promise<boolean>;
    onCreateCollection: (name: string) => Promise<ClipCollection | null>;
    onDeleteCollection: (id: number) => Promise<boolean>;
    aid?: (name: string) => string | undefined;
  } = $props();

  let localTags = $state<string[]>([...item.tags]);
  let localCollections = $state<number[]>([...item.collection_ids]);
  let tagInput = $state("");
  let tagError = $state("");
  let newName = $state("");
  let newError = $state("");
  let delBar = $state<{ id: number; name: string; count: number } | null>(null);
  let saving = $state(false);
  let creating = $state(false);

  const suggestions = $derived(
    allTags
      .filter((tag) => !localTags.some((own) => own.toLowerCase() === tag.name.toLowerCase()))
      .slice(0, 8),
  );

  const previewText = $derived(item.secret ? "•••••• 已隐藏" : item.preview || item.text || "—");

  function addTag(raw: string) {
    const tag = normalizeTag(raw);
    tagError = "";
    if (!tag) return false;
    if (localTags.some((own) => own.toLowerCase() === tag.toLowerCase())) {
      tagError = "已有同名标签";
      return false;
    }
    if (localTags.length >= 5) {
      tagError = "最多 5 个标签";
      return false;
    }
    localTags = [...localTags, tag];
    return true;
  }

  function submitTag() {
    if (addTag(tagInput)) tagInput = "";
  }

  function toggleCollection(id: number) {
    localCollections = localCollections.includes(id)
      ? localCollections.filter((value) => value !== id)
      : [...localCollections, id];
  }

  async function createCollection() {
    const trimmed = newName.trim();
    newError = "";
    if (!trimmed || creating) return;
    creating = true;
    const created = await onCreateCollection(trimmed);
    creating = false;
    if (!created) {
      newError = "集合名称为空、重复或创建失败";
      return;
    }
    if (!localCollections.includes(created.id)) localCollections = [...localCollections, created.id];
    newName = "";
  }

  async function confirmDeleteCollection() {
    if (!delBar || saving) return;
    const ok = await onDeleteCollection(delBar.id);
    if (ok) {
      localCollections = localCollections.filter((value) => value !== delBar!.id);
      delBar = null;
    }
  }

  async function save() {
    if (saving) return;
    saving = true;
    await onSave(localTags, localCollections);
    saving = false;
  }

  function onContainerKey(event: KeyboardEvent) {
    if (event.defaultPrevented) return;
    if (event.key === "Escape" && delBar) {
      event.preventDefault();
      event.stopPropagation();
      delBar = null;
    }
  }
</script>

<div class="clip-pop clip-pop--organize clip-s-org" role="dialog" aria-label="整理当前条" onkeydown={onContainerKey} data-od-id={aid("pop")}>
  <div class="clip-pop-head" data-od-id={aid("pop-head")}>
    <div>
      <h2 class="clip-pop-title"><svg viewBox="0 0 16 16" aria-hidden="true"><path d="M2.6 4.2h10.8M2.6 8h10.8M2.6 11.8h6.2"/><circle cx="12.2" cy="11.8" r="1.3" fill="currentColor" stroke="none"/></svg>整理这一条</h2>
      <p class="clip-pop-sub">标签与集合只影响当前条；保存后立即在条内筛选生效。</p>
    </div>
    <button type="button" class="clip-pop-close" aria-label="关闭整理" onclick={onClose}>×</button>
  </div>
  <div class="clip-pop-body" data-od-id={aid("pop-body")}>
    <div class="clip-s-org-now">
      <span class="clip-appic clip-appic--{appKey(item)}">{appLetter(item)}</span>
      <div class="clip-s-org-main">
        <span class="clip-s-org-meta"><b>{sourceName(item)}</b> · <span>{formatRelativeTime(item.created_at)}</span> · <span>{typeLabel(item)}</span></span>
        <code class="clip-s-org-code">{item.name ? `${item.name} · ` : ""}{previewText}</code>
      </div>
      <span class="clip-s-org-badge">当前条</span>
    </div>
    <div class="clip-s-orgsec">
      <div class="clip-s-sectitle">标签<small>用于搜索与筛选</small><span class="count">{localTags.length} / 5</span></div>
      <div class="clip-s-tags">
        {#each localTags as tag (tag)}
          <button type="button" class="clip-s-tag" title="移除标签" onclick={() => (localTags = localTags.filter((value) => value !== tag))}>{tag}<span class="x">×</span></button>
        {/each}
        {#if localTags.length === 0}<span class="clip-s-tags-empty">还没有标签</span>{/if}
      </div>
      <div class="clip-s-addrow">
        <input class="clip-input" type="text" maxlength="12" placeholder="输入标签，回车添加（如：发布）" aria-label="添加标签" spellcheck="false" autocomplete="off" bind:value={tagInput} onkeydown={(event) => { if (event.key === "Enter") { event.preventDefault(); submitTag(); } }} />
        <button type="button" class="clip-btn clip-btn--sm" onclick={submitTag}>添加标签</button>
      </div>
      {#if suggestions.length > 0}
        <div class="clip-s-suggest"><span>建议</span>{#each suggestions as tag (tag.name)}<button type="button" class="clip-s-sugbtn" onclick={() => addTag(tag.name)}><span class="plus">＋</span>{tag.name}</button>{/each}</div>
      {/if}
      {#if tagError}<p class="clip-notice clip-notice--error" role="alert">{tagError}</p>{/if}
    </div>
    <div class="clip-s-orgsec">
      <div class="clip-s-sectitle">集合<small>可多选；删除集合不影响其中的条目</small></div>
      <div class="clip-s-colls">
        {#each collections as collection (collection.id)}
          <div class="clip-s-collrow">
            <label><input class="clip-checkbox" type="checkbox" checked={localCollections.includes(collection.id)} onchange={() => toggleCollection(collection.id)} /><span class="clip-coll-name">{collection.name}</span><span class="n">{collection.count}</span></label>
            <button type="button" class="clip-s-collx" aria-label={`删除集合 ${collection.name}`} title="删除集合" onclick={() => (delBar = { id: collection.id, name: collection.name, count: collection.count })}>×</button>
          </div>
        {/each}
        {#if collections.length === 0}<span class="clip-s-tags-empty">还没有集合</span>{/if}
      </div>
      <div class="clip-s-newrow">
        <input class="clip-input" type="text" maxlength="12" placeholder="新建集合并加入，如：发布" aria-label="新建集合名称" spellcheck="false" autocomplete="off" bind:value={newName} oninput={() => (newError = "")} onkeydown={(event) => { if (event.key === "Enter") { event.preventDefault(); void createCollection(); } }} />
        <button type="button" class="clip-btn clip-btn--sm clip-btn--tint" disabled={!newName.trim() || creating} onclick={() => void createCollection()}>新建并加入</button>
      </div>
      {#if newError}<p class="clip-notice clip-notice--error" role="alert">{newError}</p>{/if}
    </div>
    {#if delBar}
      <div class="clip-s-delbar" role="alertdialog" aria-label="删除集合确认">
        <span class="txt"><b>删除集合「{delBar.name}」？</b> <span>集合内 {delBar.count} 条内容不受影响，仍保留在全部历史中，只移除这个归属。</span></span>
        <button type="button" class="clip-btn clip-btn--sm" onclick={() => (delBar = null)}>取消</button>
        <button type="button" class="clip-btn clip-btn--sm clip-btn--danger" disabled={saving} onclick={() => void confirmDeleteCollection()}>删除集合</button>
      </div>
    {/if}
  </div>
  <div class="clip-pop-foot" data-od-id={aid("pop-foot")}>
    <span class="clip-pop-sub">{localTags.length} 个标签 · {localCollections.length} 个集合</span><span class="clip-spring"></span>
    <button type="button" class="clip-btn" disabled={saving} onclick={onClose}>取消</button>
    <button type="button" class="clip-btn clip-btn--primary" disabled={saving} onclick={() => void save()}>保存</button>
  </div>
</div>
