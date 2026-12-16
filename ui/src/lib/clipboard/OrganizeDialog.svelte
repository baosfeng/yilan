<script lang="ts">
  import { untrack } from "svelte";
  import * as api from "./api";
  import { parseTags } from "./organize";
  import type { ClipCollection, ClipItem, ClipTag } from "./types";

  /// 条目标签 / 集合整理弹层（M12.5）：标签用逗号/顿号/换行分隔，集合可勾选 / 新建 / 删除。
  let {
    item,
    tags,
    collections,
    onclose,
    onsaved,
  }: {
    item: ClipItem;
    tags: ClipTag[];
    collections: ClipCollection[];
    onclose: () => void;
    onsaved: () => void;
  } = $props();

  let tagInput = $state(untrack(() => item.tags.join(", ")));
  let selected = $state<Set<number>>(new Set(untrack(() => item.collection_ids)));
  let localCollections = $state<ClipCollection[]>(
    untrack(() => collections.map((entry) => ({ ...entry }))),
  );
  let newName = $state("");
  let error = $state<string | null>(null);
  let notice = $state<string | null>(null);
  let busy = $state(false);

  const pendingTags = $derived(parseTags(tagInput));
  const suggestions = $derived(
    tags
      .map((entry) => entry.name)
      .filter((name) => !pendingTags.some((tag) => tag.toLowerCase() === name.toLowerCase()))
      .slice(0, 8),
  );

  function toggleCollection(id: number): void {
    const next = new Set(selected);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    selected = next;
  }

  function addSuggestion(name: string): void {
    tagInput = [...pendingTags, name].join(", ");
  }

  async function createCollection(): Promise<void> {
    if (busy) return;
    busy = true;
    error = null;
    try {
      const created = await api.clipboardSaveCollection(newName.trim());
      if (!created) {
        error = "新建失败：名称为空、重复或超过 40 字";
      } else {
        localCollections = [...localCollections, created];
        selected = new Set([...selected, created.id]);
        newName = "";
        notice = `已新建集合「${created.name}」`;
        onsaved();
      }
    } catch {
      error = "新建集合失败";
    }
    busy = false;
  }

  async function deleteCollection(id: number): Promise<void> {
    if (busy) return;
    busy = true;
    error = null;
    try {
      const ok = await api.clipboardDeleteCollection(id);
      if (!ok) error = "集合已不存在";
      localCollections = localCollections.filter((entry) => entry.id !== id);
      const next = new Set(selected);
      next.delete(id);
      selected = next;
      if (ok) onsaved();
    } catch {
      error = "删除集合失败";
    }
    busy = false;
  }

  async function save(): Promise<void> {
    if (busy) return;
    busy = true;
    error = null;
    try {
      const savedTags = await api.clipboardSetTags(item.id, pendingTags);
      if (!savedTags) {
        error = "保存标签失败：条目已不存在";
        busy = false;
        return;
      }
      const savedCollections = await api.clipboardSetCollections(item.id, [...selected]);
      if (!savedCollections) {
        error = "保存集合失败";
        busy = false;
        return;
      }
      onsaved();
      onclose();
    } catch {
      error = "保存失败";
    }
    busy = false;
  }
</script>

<div class="mask" role="dialog" aria-modal="true" aria-label="整理条目" data-testid="organize-dialog">
  <div class="sheet">
    <header>
      <h2>整理条目</h2>
      <button type="button" class="close" aria-label="关闭整理" onclick={onclose}>×</button>
    </header>
    <p class="snip" title={item.text ?? item.preview}>{item.preview || "—"}</p>

    <section>
      <label class="field">
        <span>标签</span>
        <input
          bind:value={tagInput}
          data-testid="organize-tag-input"
          type="text"
          placeholder="用逗号、顿号或换行分隔，如：工作, 常用"
          spellcheck="false"
        />
      </label>
      <div class="chips">
        {#each pendingTags as tag (tag)}
          <span class="chip">#{tag}</span>
        {/each}
        {#if pendingTags.length === 0}<span class="empty">未设置标签</span>{/if}
      </div>
      {#if suggestions.length > 0}
        <div class="suggest">
          <span>已有：</span>
          {#each suggestions as name (name)}
            <button type="button" class="suggest-chip" onclick={() => addSuggestion(name)}>+ {name}</button>
          {/each}
        </div>
      {/if}
    </section>

    <section>
      <span class="section-title">集合</span>
      <div class="collections">
        {#each localCollections as collection (collection.id)}
          <div class="collection-row">
            <label>
              <input
                type="checkbox"
                checked={selected.has(collection.id)}
                onchange={() => toggleCollection(collection.id)}
              />
              <span class="name">{collection.name}</span>
              <span class="n">{collection.count}</span>
            </label>
            <button
              type="button"
              class="x"
              title={`删除集合「${collection.name}」（不会删除条目）`}
              aria-label={`删除集合 ${collection.name}`}
              onclick={() => deleteCollection(collection.id)}
            >×</button>
          </div>
        {:else}
          <p class="empty">还没有集合，先在下面新建。</p>
        {/each}
      </div>
      <div class="new-row">
        <input
          bind:value={newName}
          data-testid="collection-new-input"
          type="text"
          maxlength="40"
          placeholder="新集合名称"
          spellcheck="false"
          onkeydown={(event) => { if (event.key === "Enter") void createCollection(); }}
        />
        <button type="button" data-testid="collection-create" disabled={busy || !newName.trim()} onclick={createCollection}>新建并加入</button>
      </div>
    </section>

    {#if notice}<p class="notice" role="status">{notice}</p>{/if}
    {#if error}<p class="notice error" role="alert">{error}</p>{/if}

    <div class="actions">
      <button type="button" class="ghost" onclick={onclose}>取消</button>
      <button type="button" class="primary" data-testid="organize-save" disabled={busy} onclick={save}>
        {busy ? "保存中…" : "保存"}
      </button>
    </div>
  </div>
</div>

<style>
  .mask {
    position: fixed; inset: 0; z-index: 34; display: flex; align-items: center; justify-content: center;
    padding: 18px; background: rgba(15, 23, 42, 0.28); backdrop-filter: blur(1.5px);
  }
  .sheet {
    width: 100%; max-width: 380px; max-height: 88%; overflow-y: auto; display: flex; flex-direction: column;
    gap: 9px; padding: 13px 15px 12px; border: 1px solid var(--line); border-radius: 10px;
    background: var(--card); box-shadow: 0 14px 40px rgba(15, 23, 42, 0.26); color: var(--ink);
  }
  header { display: flex; align-items: center; justify-content: space-between; }
  h2 { margin: 0; font-size: 13px; font-weight: 650; }
  .close { border: 0; background: transparent; color: var(--ink-3); font-size: 18px; line-height: 1; cursor: pointer; }
  .snip { margin: -3px 0 0; font-size: 10px; color: var(--ink-3); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  section { display: flex; flex-direction: column; gap: 5px; }
  .field { display: flex; flex-direction: column; gap: 3px; font-size: 10px; color: var(--ink-3); }
  .section-title { font-size: 10px; color: var(--ink-3); }
  input[type="text"] {
    width: 100%; box-sizing: border-box; padding: 5px 8px; border: 1px solid var(--line); border-radius: 7px;
    background: rgba(255, 255, 255, 0.7); color: var(--ink); font: inherit; font-size: 11.5px;
  }
  input[type="text"]:focus { outline: 0; border-color: color-mix(in srgb, var(--blue) 45%, var(--line)); box-shadow: 0 0 0 2px color-mix(in srgb, var(--blue) 12%, transparent); }
  .chips { display: flex; flex-wrap: wrap; gap: 4px; }
  .chip { font-size: 10px; line-height: 16px; padding: 0 6px; border-radius: 999px; color: color-mix(in srgb, var(--blue) 80%, var(--ink)); background: color-mix(in srgb, var(--blue) 9%, transparent); }
  .empty { margin: 0; font-size: 10px; color: var(--ink-3); }
  .suggest { display: flex; flex-wrap: wrap; align-items: center; gap: 4px; font-size: 9.5px; color: var(--ink-3); }
  .suggest-chip { border: 1px solid var(--line); background: transparent; color: var(--ink-2); font: inherit; font-size: 9.5px; line-height: 16px; padding: 0 6px; border-radius: 999px; cursor: pointer; }
  .suggest-chip:hover { color: var(--blue); border-color: color-mix(in srgb, var(--blue) 40%, var(--line)); }
  .collections { display: flex; flex-direction: column; gap: 3px; max-height: 118px; overflow-y: auto; }
  .collection-row { display: flex; align-items: center; gap: 6px; }
  .collection-row label { flex: 1 1 auto; display: flex; align-items: center; gap: 6px; font-size: 11px; color: var(--ink-2); cursor: pointer; min-width: 0; }
  .collection-row .name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .collection-row .n { margin-left: auto; font-size: 9.5px; color: var(--ink-3); font-variant-numeric: tabular-nums; }
  .collection-row input[type="checkbox"] { accent-color: var(--blue); margin: 0; }
  .x { border: 0; background: transparent; color: var(--ink-3); font-size: 13px; line-height: 1; cursor: pointer; padding: 0 2px; }
  .x:hover { color: var(--red); }
  .new-row { display: flex; gap: 6px; }
  .new-row input { flex: 1 1 auto; min-width: 0; }
  .new-row button { flex: 0 0 auto; }
  .notice { margin: 0; font-size: 10px; color: var(--ink-2); }
  .notice.error { color: var(--red); }
  .actions { display: flex; justify-content: flex-end; gap: 6px; }
  button { font: inherit; font-size: 10.5px; line-height: 20px; padding: 0 9px; border-radius: 6px; border: 1px solid var(--line); background: var(--card); color: var(--ink-2); cursor: pointer; }
  button.primary { color: var(--blue); border-color: color-mix(in srgb, var(--blue) 36%, var(--line)); background: color-mix(in srgb, var(--blue) 8%, var(--card)); font-weight: 600; }
  button:disabled { opacity: 0.5; cursor: default; }
  button:focus-visible { outline: 2px solid color-mix(in srgb, var(--blue) 55%, transparent); outline-offset: 1px; }
</style>
