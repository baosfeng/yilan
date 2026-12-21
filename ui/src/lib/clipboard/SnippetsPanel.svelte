<script lang="ts">
  import { onMount } from "svelte";
  import * as api from "./api";
  import type { ClipSnippet, ClipSnippetInput } from "./types";

  /// 片段面板（M12.6）：列表 / 新建 / 编辑 / 删除 / 占位符预览 / 直接粘贴。
  let { onclose }: { onclose: () => void } = $props();

  let snippets = $state<ClipSnippet[]>([]);
  let loading = $state(true);
  let editing = $state<ClipSnippetInput | null>(null);
  let preview = $state("");
  let notice = $state<string | null>(null);
  let busy = $state(false);
  let confirmDeleteId = $state<string | null>(null);
  const BODY_PLACEHOLDER = "——\n{{date}} {{weekday}}";
  const TOKENS = ["{{date}}", "{{time}}", "{{datetime}}", "{{weekday}}", "{{timestamp}}"];
  let nameEl: HTMLInputElement | undefined = $state();
  let previewTimer: ReturnType<typeof setTimeout> | undefined;
  let dialogEl: HTMLElement | undefined = $state();
  let returnFocus: HTMLElement | null = null;

  /// 只在最内层弹层处理 Esc：捕获阶段拦截并关闭，不影响输入框里的其它按键。
  function onWindowKeydown(event: KeyboardEvent): void {
    if (event.key !== "Escape" || event.defaultPrevented) return;
    const target = event.target instanceof Element ? event.target : null;
    const owner = target?.closest('[role="dialog"]');
    if (owner && dialogEl && owner !== dialogEl) return;
    event.preventDefault();
    event.stopPropagation();
    onclose();
  }

  async function load(): Promise<void> {
    try {
      snippets = await api.clipboardSnippets();
    } catch {
      notice = "片段列表读取失败";
    }
    loading = false;
  }

  onMount(() => {
    const active = document.activeElement;
    if (active instanceof HTMLElement && active !== document.body && active.isConnected) returnFocus = active;
    dialogEl?.focus();
    window.addEventListener("keydown", onWindowKeydown, true);
    void load();
    return () => {
      clearTimeout(previewTimer);
      window.removeEventListener("keydown", onWindowKeydown, true);
      if (returnFocus?.isConnected) returnFocus.focus();
    };
  });

  async function refreshPreview(body: string): Promise<void> {
    try {
      preview = await api.clipboardRenderTemplate(body);
    } catch {
      preview = body;
    }
  }

  function queuePreview(): void {
    clearTimeout(previewTimer);
    const body = editing?.body ?? "";
    previewTimer = setTimeout(() => void refreshPreview(body), 120);
  }

  function openNew(): void {
    notice = null;
    editing = { id: null, name: "", body: "" };
    preview = "";
    queueMicrotask(() => nameEl?.focus());
  }

  function openEdit(snippet: ClipSnippet): void {
    notice = null;
    editing = { id: snippet.id, name: snippet.name, body: snippet.body };
    void refreshPreview(snippet.body);
    queueMicrotask(() => nameEl?.focus());
  }

  async function save(): Promise<void> {
    if (!editing || busy) return;
    busy = true;
    try {
      const saved = await api.clipboardSaveSnippet({
        id: editing.id,
        name: editing.name.trim(),
        body: editing.body,
      });
      if (!saved) {
        notice = "保存失败：名称与内容不能为空（名称 ≤ 60 字，内容 ≤ 1 MiB）";
      } else {
        notice = "已保存片段";
        editing = null;
        await load();
      }
    } catch {
      notice = "保存失败";
    }
    busy = false;
  }

  async function remove(id: string): Promise<void> {
    busy = true;
    try {
      const ok = await api.clipboardDeleteSnippet(id);
      notice = ok ? "已删除片段" : "片段已不存在";
      confirmDeleteId = null;
      if (editing?.id === id) editing = null;
      await load();
    } catch {
      notice = "删除失败";
    }
    busy = false;
  }

  async function paste(snippet: ClipSnippet, mode: "paste" | "copy"): Promise<void> {
    try {
      const result = await api.clipboardPasteSnippet(snippet.id, mode);
      notice = result.message;
      if (mode === "paste" && result.outcome === "copied_only") notice = `${result.message}（未粘贴，可手动 ⌘V）`;
      await load();
    } catch {
      notice = "粘贴失败";
    }
  }

  function rendered(snippet: ClipSnippet): string {
    return snippet.body.replace(/\s+/g, " ").slice(0, 70);
  }
</script>

<div class="mask" role="dialog" aria-modal="true" aria-label="片段" data-testid="snippets-panel" bind:this={dialogEl} tabindex="-1">
  <div class="sheet">
    <header>
      <div>
        <h2>片段</h2>
        <p class="sub">复用型文本模板；占位符在粘贴时按当前时间渲染</p>
      </div>
      <button type="button" class="close" aria-label="关闭片段" data-testid="snippet-close" onclick={onclose}>×</button>
    </header>

    {#if editing}
      <div class="editor" data-testid="snippet-editor">
        <label>
          <span>名称</span>
          <input
            bind:this={nameEl}
            bind:value={editing.name}
            data-testid="snippet-name-input"
            type="text"
            maxlength="60"
            placeholder="如：邮件签名"
            spellcheck="false"
          />
        </label>
        <label>
          <span>内容</span>
          <textarea
            bind:value={editing.body}
            data-testid="snippet-body-input"
            oninput={queuePreview}
            rows="4"
            placeholder={BODY_PLACEHOLDER}
            spellcheck="false"
          ></textarea>
        </label>
        <p class="tokens">
          占位符：
          {#each TOKENS as token (token)}<code>{token}</code>{/each}
        </p>
        <div class="preview" data-testid="snippet-preview">
          <span class="preview-label">预览</span>
          <pre>{preview || "（输入内容后显示渲染结果）"}</pre>
        </div>
        {#if notice}<p class="notice error" role="alert">{notice}</p>{/if}
        <div class="actions">
          <button type="button" class="ghost" disabled={busy} onclick={() => (editing = null)}>取消</button>
          <button type="button" class="primary" data-testid="snippet-save" disabled={busy} onclick={save}>
            {busy ? "保存中…" : "保存片段"}
          </button>
        </div>
      </div>
    {:else}
      <div class="topline">
        <button type="button" class="primary" data-testid="snippet-new" onclick={openNew}>＋ 新建片段</button>
        {#if notice}<span class="notice" role="status">{notice}</span>{/if}
      </div>
      <div class="list">
        {#if loading}
          <p class="hint">加载中…</p>
        {:else if snippets.length === 0}
          <p class="hint">还没有片段。新建一个邮件签名、发布记录或站会模板。</p>
        {:else}
          {#each snippets as snippet (snippet.id)}
            <article class="item" data-testid="snippet-item">
              <div class="item-head">
                <strong>{snippet.name}</strong>
                <span class="uses">用过 {snippet.use_count} 次</span>
              </div>
              <p class="body" title={snippet.body}>{rendered(snippet)}</p>
              <div class="item-actions">
                <button type="button" class="primary small" data-testid="snippet-paste" onclick={() => paste(snippet, "paste")}>粘贴</button>
                <button type="button" class="small" data-testid="snippet-copy" onclick={() => paste(snippet, "copy")}>复制</button>
                <button type="button" class="small" data-testid="snippet-edit" onclick={() => openEdit(snippet)}>编辑</button>
                {#if confirmDeleteId === snippet.id}
                  <button type="button" class="danger small" data-testid="snippet-delete-confirm" disabled={busy} onclick={() => remove(snippet.id)}>确认删除</button>
                  <button type="button" class="small" onclick={() => (confirmDeleteId = null)}>取消</button>
                {:else}
                  <button type="button" class="danger small" onclick={() => (confirmDeleteId = snippet.id)}>删除</button>
                {/if}
              </div>
            </article>
          {/each}
        {/if}
      </div>
    {/if}
  </div>
</div>

<style>
  .mask {
    position: fixed;
    inset: 0;
    z-index: 30;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 18px;
    background: var(--scrim);
  }

  .mask:focus { outline: none; }

  .sheet {
    width: 100%;
    max-width: 440px;
    max-height: 88%;
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px 14px;
    border: 1px solid var(--hairline);
    border-radius: var(--r-card);
    background: linear-gradient(var(--raised), var(--raised)), var(--raised);
    box-shadow: var(--shadow-pop);
    color: var(--ink);
  }

  header { display: flex; align-items: flex-start; justify-content: space-between; gap: 8px; }
  h2 { margin: 0; font-size: 15px; font-weight: 700; letter-spacing: -0.01em; }
  .sub { margin: 2px 0 0; font-size: 11.5px; color: var(--ink-3); }
  .close { border: 0; background: transparent; color: var(--ink-3); font-size: 18px; line-height: 1; cursor: pointer; padding: 0 2px; }
  .close:hover { color: var(--ink); }
  .topline { display: flex; align-items: center; gap: 8px; }
  .list { flex: 1 1 auto; min-height: 0; overflow-y: auto; display: flex; flex-direction: column; gap: 6px; }

  .item {
    padding: 8px 10px 7px;
    border: 1px solid var(--hairline);
    border-radius: 9px;
    background: var(--card);
  }

  .item-head { display: flex; align-items: baseline; justify-content: space-between; gap: 8px; }
  .item-head strong { font-size: 12.5px; font-weight: 600; }
  .uses { font-size: 11px; color: var(--ink-3); white-space: nowrap; font-variant-numeric: tabular-nums; }
  .body { margin: 3px 0 6px; font-size: 12px; line-height: 1.45; color: var(--ink-2); white-space: pre-wrap; overflow-wrap: anywhere; }
  .item-actions { display: flex; gap: 5px; flex-wrap: wrap; }
  .hint { margin: 24px 0; text-align: center; font-size: 12px; color: var(--ink-3); }
  .editor { display: flex; flex-direction: column; gap: 8px; min-height: 0; overflow-y: auto; }
  label { display: flex; flex-direction: column; gap: 3px; font-size: 11.5px; color: var(--ink-3); }

  input, textarea {
    width: 100%;
    box-sizing: border-box;
    padding: 6px 8px;
    border: 1px solid var(--hairline);
    border-radius: var(--r-control);
    background: var(--control);
    color: var(--ink);
    font: inherit;
    font-size: 12.5px;
    line-height: 1.45;
  }

  textarea { resize: vertical; min-height: 74px; font-family: var(--font-mono); }
  input:focus, textarea:focus { outline: 0; border-color: color-mix(in srgb, var(--accent) 45%, var(--hairline)); box-shadow: 0 0 0 2px color-mix(in srgb, var(--accent) 12%, transparent); }
  .tokens { margin: 0; font-size: 11px; line-height: 1.6; color: var(--ink-3); }
  .tokens code { font-size: 11px; padding: 0 4px; border-radius: 4px; background: var(--fill); color: var(--ink-2); }
  .preview { padding: 6px 8px; border: 1px dashed var(--hairline); border-radius: var(--r-control); background: var(--fill); }
  .preview-label { font-size: 11px; color: var(--ink-3); }
  .preview pre { margin: 2px 0 0; font: inherit; font-size: 12px; line-height: 1.45; color: var(--ink-2); white-space: pre-wrap; overflow-wrap: anywhere; }
  .notice { font-size: 11.5px; color: var(--ink-2); }
  .notice.error { color: var(--danger); }
  .actions { display: flex; justify-content: flex-end; gap: 6px; }

  button {
    font: inherit;
    font-size: 12px;
    height: 26px;
    line-height: 24px;
    padding: 0 10px;
    border-radius: var(--r-control);
    border: 1px solid var(--hairline);
    background: var(--control);
    color: var(--ink-2);
    cursor: pointer;
    white-space: nowrap;
  }

  button.small { height: 24px; line-height: 22px; padding: 0 8px; font-size: 11.5px; }
  button.primary { color: var(--on-accent); background: var(--accent); border-color: transparent; font-weight: 600; }
  button.primary:hover:not(:disabled) { background: var(--accent-hover); }
  /* 每条片段一个「粘贴」：用 accent 淡底替代实心蓝块，避免列表被 3 块主按钮压住。 */
  .item .primary { background: var(--accent-tint); color: var(--accent-ink); }
  .item .primary:hover:not(:disabled) { background: color-mix(in srgb, var(--accent) 20%, transparent); }
  button.danger:hover:not(:disabled) { color: var(--danger); border-color: color-mix(in srgb, var(--danger) 40%, var(--hairline)); }
  button:disabled { opacity: 0.5; cursor: default; }
  button:focus-visible { outline: 2px solid color-mix(in srgb, var(--accent) 55%, transparent); outline-offset: 1px; }
</style>
