<script lang="ts">
  import type { ClipSnippet, ClipSnippetInput } from "./types";
  import { defaultFillValues, placeholderTokens, renderWithValues } from "./popup";

  let {
    snippets,
    startEditor = null,
    onClose,
    onPaste,
    onCopy,
    onSave,
    onDelete,
    aid = () => undefined,
  }: {
    snippets: ClipSnippet[];
    startEditor?: { id: string | null; name: string; body: string } | null;
    onClose: () => void;
    onPaste: (snippet: ClipSnippet, rendered: string) => void;
    onCopy: (snippet: ClipSnippet, rendered: string) => void;
    onSave: (input: ClipSnippetInput) => Promise<boolean>;
    onDelete: (id: string) => Promise<boolean>;
    aid?: (name: string) => string | undefined;
  } = $props();

  let q = $state("");
  let selectedId = $state<string | null>(startEditor ? startEditor.id : null);
  let values = $state<Record<string, string>>({});
  let editing = $state<{ id: string | null; name: string; body: string } | null>(startEditor ? { ...startEditor } : null);
  let saveError = $state("");
  let notice = $state("");
  let saving = $state(false);
  let noticeTimer: ReturnType<typeof setTimeout> | undefined;
  let initKey = "";

  const filtered = $derived.by(() => {
    const needle = q.trim().toLowerCase();
    if (!needle) return snippets;
    return snippets.filter((item) => `${item.name}\n${item.body}`.toLowerCase().includes(needle));
  });
  const selected = $derived(filtered.find((item) => item.id === selectedId) ?? filtered[0] ?? null);
  const tokens = $derived(selected ? placeholderTokens(selected.body).slice(0, 3) : []);
  const rendered = $derived(selected ? renderWithValues(selected.body, values) : "");

  $effect(() => {
    if (filtered.length > 0 && !filtered.some((item) => item.id === selectedId)) {
      selectedId = filtered[0].id;
    }
  });

  $effect(() => {
    const current = selected;
    const key = current ? `${current.id}:${current.body}` : "";
    if (key === initKey) return;
    initKey = key;
    values = current ? defaultFillValues(placeholderTokens(current.body).slice(0, 3)) : {};
  });

  function flash(message: string) {
    notice = message;
    clearTimeout(noticeTimer);
    noticeTimer = setTimeout(() => (notice = ""), 1800);
  }

  async function saveEditor() {
    if (!editing || saving) return;
    const name = editing.name.trim();
    const body = editing.body.trim();
    if (!name) { saveError = "请输入片段名称"; return; }
    if (!body) { saveError = "请输入片段正文"; return; }
    saving = true;
    const ok = await onSave({ id: editing.id, name, body });
    saving = false;
    if (!ok) { saveError = "保存失败，请检查名称与正文"; return; }
    selectedId = editing.id;
    editing = null;
    saveError = "";
    flash("片段已保存");
  }

  async function removeEditing() {
    if (!editing?.id || saving) return;
    saving = true;
    const ok = await onDelete(editing.id);
    saving = false;
    if (!ok) { saveError = "删除片段失败"; return; }
    editing = null;
    saveError = "";
    flash("片段已删除");
  }

  function pasteSelected() {
    if (!selected || editing) return;
    onPaste(selected, rendered);
  }

  function onContainerKey(event: KeyboardEvent) {
    if (event.defaultPrevented) return;
    const target = event.target as HTMLElement | null;
    if (editing) {
      if (event.key === "Escape") {
        event.preventDefault();
        event.stopPropagation();
        editing = null;
        saveError = "";
      } else if ((event.metaKey || event.ctrlKey) && event.key === "Enter") {
        event.preventDefault();
        void saveEditor();
      }
      return;
    }
    if (event.key === "Enter" && !(target && target.closest("button, .clip-snip")) && !(target instanceof HTMLTextAreaElement)) {
      if (target && target.closest(".clip-pop-foot, .clip-pop-close")) return;
      event.preventDefault();
      pasteSelected();
    }
  }
</script>

<div class="clip-pop clip-pop--snippets" role="dialog" aria-label="片段" onkeydown={onContainerKey} data-od-id={aid("pop")}>
  <div class="clip-pop-head" data-od-id={aid("pop-head")}>
    <div>
      <h2 class="clip-pop-title">{editing ? (editing.id ? "编辑片段" : "新建片段") : "片段 · 复用型文本模板"}</h2>
      <p class="clip-pop-sub">{editing ? "正文支持 {{date}} / {{weekday}} 等内置占位符与自定义 {{字段}}（最多 3 个）" : "占位符在粘贴时按当前时间渲染；含占位符的片段先填 1 行字段（最多 3 个），再按 ↵ 粘贴"}</p>
    </div>
    <button type="button" class="clip-pop-close" aria-label="关闭片段" onclick={onClose}>×</button>
  </div>
  {#if editing}
    <div class="clip-pop-body" data-od-id={aid("pop-body")}>
      <div class="clip-field">名称<input class="clip-input" type="text" maxlength="60" placeholder="片段名称" aria-label="片段名称" spellcheck="false" bind:value={editing.name} /></div>
      <div class="clip-field" style="margin-top:8px">正文<textarea class="clip-textarea" rows="6" placeholder={"片段正文，可用 {{date}} 等占位符"} aria-label="片段正文" spellcheck="false" bind:value={editing.body}></textarea></div>
      {#if saveError}<p class="clip-notice clip-notice--error" role="alert" style="margin-top:6px">{saveError}</p>{/if}
    </div>
    <div class="clip-pop-foot" data-od-id={aid("pop-foot")}>
      {#if editing.id}<button type="button" class="clip-btn clip-btn--sm clip-btn--danger" disabled={saving} onclick={() => void removeEditing()}>删除片段</button>{/if}
      <span class="clip-spring"></span>
      <button type="button" class="clip-btn" disabled={saving} onclick={() => { editing = null; saveError = ""; }}>取消</button>
      <button type="button" class="clip-btn clip-btn--primary" disabled={saving} onclick={() => void saveEditor()}>保存片段</button>
    </div>
  {:else}
    <div class="clip-snips-top" data-od-id={aid("pop-top")}>
      <label class="clip-snips-search"><svg viewBox="0 0 14 14" aria-hidden="true"><circle cx="6.2" cy="6.2" r="4"/><path d="m9.4 9.4 3 3"/></svg><input type="search" placeholder="搜索片段…" aria-label="搜索片段" spellcheck="false" autocomplete="off" bind:value={q} /></label>
      <button type="button" class="clip-btn clip-btn--sm" onclick={() => { editing = { id: null, name: "", body: selected ? "" : "" }; saveError = ""; }}>＋ 新建片段</button>
      <span class="clip-empty-note">点卡片选中 · 双击或 ↵ 粘贴 · Esc 返回历史</span>
      <span class="clip-spring"></span>
      {#if notice}<span class="clip-notice clip-notice--ok" role="status">{notice}</span>{/if}
    </div>
    <div class="clip-pop-body" data-od-id={aid("pop-body")}>
      <div class="clip-snips-grid">
        {#each filtered as snippet (snippet.id)}
          <div class="clip-snip" class:is-on={selected?.id === snippet.id} role="button" tabindex="0" onclick={() => (selectedId = snippet.id)} ondblclick={() => { selectedId = snippet.id; onPaste(snippet, renderWithValues(snippet.body, selected?.id === snippet.id ? values : defaultFillValues(placeholderTokens(snippet.body).slice(0, 3)))); }}>
            <div class="clip-snip-head"><span class="clip-snip-name">{snippet.name}</span><span class="clip-snip-uses">用过 {snippet.use_count} 次</span></div>
            <p class="clip-snip-prev">{snippet.body}</p>
          </div>
        {/each}
        {#if filtered.length === 0}<p class="clip-hint">{snippets.length === 0 ? "还没有片段 · 点「＋ 新建片段」或用 ⌘S 把选中文本存为片段" : `没有匹配“${q.trim()}”的片段`}</p>{/if}
      </div>
      {#if selected}
        <div class="clip-snips-fill">
          <div class="clip-fill-row">
            <span class="clip-fill-label">{tokens.length ? "填写占位符 · " : "正文预览 · "}{selected.name}</span>
            {#each tokens as token (token)}
              <label class="clip-fill-field">{"{{" + token + "}}"}<input type="text" value={values[token] ?? ""} spellcheck="false" aria-label={`填写 ${token}`} oninput={(event) => (values = { ...values, [token]: event.currentTarget.value })} /></label>
            {/each}
            {#if tokens.length}<span class="clip-spring"></span><span class="clip-empty-note">最多 3 个字段</span>{/if}
          </div>
          <pre class="clip-render"><b>实时预览</b>{rendered}</pre>
        </div>
      {/if}
    </div>
    <div class="clip-pop-foot" data-od-id={aid("pop-foot")}>
      <span class="clip-pop-sub">片段来自主面板 › 片段管理；此处只做选择、占位符渲染与粘贴</span><span class="clip-spring"></span>
      <button type="button" class="clip-btn clip-btn--sm" disabled={!selected} onclick={() => { if (selected) { editing = { id: selected.id, name: selected.name, body: selected.body }; saveError = ""; } }}>编辑片段</button>
      <button type="button" class="clip-btn clip-btn--sm" disabled={!selected} onclick={() => selected && onCopy(selected, rendered)}>复制渲染结果</button>
      <button type="button" class="clip-btn clip-btn--sm clip-btn--primary" disabled={!selected} onclick={pasteSelected}>粘贴片段 ↵</button>
    </div>
  {/if}
</div>
