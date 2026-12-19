<script lang="ts">
  import { untrack } from "svelte";
  import type { ClipItem, ClipKind } from "./types";
  import { formatBytesShort, formatRelativeTime } from "../format";
  import { clipboardEditText, clipboardThumbnail, thumbnailSrc } from "./api";
  import { clipPinTargets } from "./pin";
  import { SECRET_MASK } from "./secret";

  let {
    item,
    canPaste,
    oncopy,
    onpaste,
    onplainpaste,
    onpush,
    onpin,
    ondelete,
    onorganize,
    onchanged,
    onsave,
    /// M16.4 · G8：当前条目是否处于显式「显示」态（30s 后由父组件收回）。
    revealed = false,
    onreveal,
    onhide,
    onsecret,
  }: {
    item: ClipItem | null;
    canPaste: boolean;
    oncopy: (item: ClipItem) => void;
    onpaste: (item: ClipItem) => void;
    /// 粘贴为纯文本（⇧↵ 的按钮版，M12.4）。
    onplainpaste: (item: ClipItem) => void;
    onpush: (item: ClipItem) => void;
    /// M16.2：把这一条贴到屏幕（文本 / 图片 / 文件）。
    onpin: (item: ClipItem) => void;
    ondelete: (item: ClipItem) => void;
    /// 打开标签 / 集合整理弹层（M12.5）。
    onorganize: (item: ClipItem) => void;
    /// 图片另存到目录（M16.2 · G7）：仅图片态显示按钮。
    onsave: (item: ClipItem) => void;
    /// 编辑保存成功后让页面重载列表（M12.7）。
    onchanged: () => void;
    /// 当前条目是否处于显式「显示」态（30s 后由父组件收回）。
    revealed?: boolean;
    /// 敏感条目：显式显示 / 立即隐藏 / 切换敏感标记（M16.4）。
    onreveal?: (item: ClipItem) => void;
    onhide?: (item: ClipItem) => void;
    onsecret?: (item: ClipItem) => void;
  } = $props();

  /// 掩码态：secret 且未显式显示；此时 text / preview / link 都已被后端掩码。
  const masked = $derived(!!item && !!item.secret && !revealed);

  const KIND_LABEL: Record<ClipKind, string> = { text: "文本", image: "图片", file: "文件" };

  let bodyEl: HTMLDivElement | undefined = $state();
  let imageFailed = $state(false);
  /// 图片 OCR 文字复制反馈（M16.1）：短暂显示「已复制」。
  let ocrCopied = $state(false);
  let ocrTimer: number | undefined;
  let thumb = $state<string | null>(null);
  let thumbSeq = 0;

  /// 编辑态（M12.7）：只对文本条目开放；保存失败把后端原因原样显示在操作行。
  let editing = $state(false);
  let draft = $state("");
  let saving = $state(false);
  let editError = $state<string | null>(null);
  let editEl: HTMLTextAreaElement | undefined = $state();

  function startEdit(): void {
    if (!item || item.kind !== "text") return;
    draft = item.text ?? item.preview;
    editError = null;
    editing = true;
    queueMicrotask(() => editEl?.focus());
  }

  function cancelEdit(): void {
    editing = false;
    editError = null;
  }

  /// 编辑中按 Esc 只退出编辑，不让窗口级快捷键把整个面板收起来。
  function onEditorKey(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      cancelEdit();
    }
  }

  async function saveEdit(): Promise<void> {
    if (!item || saving) return;
    saving = true;
    try {
      const result = await clipboardEditText(item.id, draft);
      if (!result.ok) {
        editError = result.message || "保存失败";
      } else {
        editing = false;
        editError = null;
        onchanged();
      }
    } catch {
      editError = "保存失败";
    }
    saving = false;
  }

  /// 切条目时：详情正文滚回顶部、图片失败态复位；thumb_path 缺失再走一次 clipboard_thumbnail。
  $effect(() => {
    const id = item?.id ?? null;
    const seq = ++thumbSeq;
    untrack(() => {
      const current = item;
      imageFailed = false;
      ocrCopied = false;
      editing = false;
      editError = null;
      saving = false;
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

  /// 复制 OCR 文本（M16.1）：优先 webview clipboard，失败回退 execCommand。
  async function copyOcrText(text: string): Promise<void> {
    try {
      await navigator.clipboard.writeText(text);
    } catch {
      const area = document.createElement("textarea");
      area.value = text;
      area.setAttribute("readonly", "");
      area.style.position = "fixed";
      area.style.left = "-9999px";
      area.style.opacity = "0";
      document.body.appendChild(area);
      area.select();
      try {
        document.execCommand("copy");
      } catch {
        /* 写剪贴板失败时不给成功反馈 */
        return;
      } finally {
        area.remove();
      }
    }
    ocrCopied = true;
    window.clearTimeout(ocrTimer);
    ocrTimer = window.setTimeout(() => (ocrCopied = false), 1200);
  }

  /// 屏幕阅读器只念一个 group：正文 + 元信息；空态只念空态文案。
  const groupLabel = $derived.by(() => {
    if (!item) return "选中一条查看详情";
    const body = masked ? "敏感内容，已隐藏" : (item.text ?? item.preview).replace(/\s+/g, " ").slice(0, 120);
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
  class:editing
  class:has-ocr={!!item?.ocr_text}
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
      {#if item.edited_at}
        <span class="tag edited" title="正文经过用户编辑">已编辑</span>
      {/if}
      {#if item.secret}
        <span class="tag secret" title="敏感内容：列表与搜索只下发掩码，复制 / 粘贴仍是原文">敏感</span>
      {/if}
    </div>

    <div class="body" bind:this={bodyEl} data-testid="clip-detail-body">
      {#if editing}
        <textarea
          class="editor"
          bind:this={editEl}
          bind:value={draft}
          data-testid="clip-edit-input"
          aria-label="编辑条目正文"
          spellcheck="false"
          onkeydown={onEditorKey}
        ></textarea>
      {:else if masked}
        <div class="secret-mask" data-testid="clip-secret-mask">
          <span class="secret-mask-text">{SECRET_MASK}</span>
          <span class="muted">敏感内容 · 点「显示」查看 30 秒</span>
        </div>
      {:else if item.kind === "text" && item.link}
        <div class="link-card" data-testid="clip-link-card" title={item.link.url}>
          {#if item.link.image}
            <img
              class="link-image"
              src={item.link.image}
              alt=""
              loading="lazy"
              onerror={(event) => ((event.currentTarget as HTMLImageElement).style.display = "none")}
            />
          {/if}
          <div class="link-info">
            <div class="link-site">
              {#if item.link.icon}
                <img
                  class="link-favicon"
                  src={item.link.icon}
                  alt=""
                  loading="lazy"
                  onerror={(event) => ((event.currentTarget as HTMLImageElement).style.display = "none")}
                />
              {/if}
              <span class="link-site-name">{item.link.site?.trim() || "—"}</span>
            </div>
            <div class="link-title">{item.link.title?.trim() || item.preview}</div>
            <div class="link-url">{item.text ?? item.link.url}</div>
          </div>
        </div>
      {:else if item.kind === "text"}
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
        {#if item.ocr_text}
          <div class="ocr" data-testid="clip-ocr">
            <div class="ocr-head">
              <span class="ocr-title">图片文字</span>
              <button type="button" class="ocr-copy" onclick={() => copyOcrText(item.ocr_text ?? "")}>{ocrCopied ? "已复制" : "复制文字"}</button>
            </div>
            <pre class="ocr-text">{item.ocr_text}</pre>
          </div>
        {/if}
      {:else}
        <ul class="paths">
          {#each (item.text ?? "").split("\n").filter(Boolean) as path, index (path + index)}
            <li>{path}</li>
          {/each}
        </ul>
      {/if}
    </div>

    <div class="actions">
      {#if editing}
        {#if editError}<span class="edit-error" role="alert">{editError}</span>{/if}
        <button type="button" onclick={cancelEdit} disabled={saving}>取消</button>
        <button type="button" class="primary" data-testid="clip-edit-save" onclick={saveEdit} disabled={saving}>
          {saving ? "保存中…" : "保存"}
        </button>
      {:else}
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
        <button
          type="button"
          onclick={() => onpin(item)}
          disabled={clipPinTargets(item).length === 0}
          title={item.kind === "text" && item.text_kind === "color" ? "把颜色值贴成色块" : "把这一条贴到屏幕上"}
        >贴到屏幕</button>
        <button type="button" onclick={() => onpush(item)}>入栈</button>
        <button type="button" onclick={() => onorganize(item)} title="标签 / 集合">整理</button>
        {#if item.secret}
          {#if revealed}
            <button type="button" data-testid="clip-secret-hide" onclick={() => onhide?.(item)} title="立即回掩码">隐藏</button>
          {:else}
            <button type="button" data-testid="clip-secret-reveal" onclick={() => onreveal?.(item)} title="显式显示 30 秒，到期自动回掩码">显示</button>
          {/if}
        {/if}
        {#if item.kind === "text" && !masked}
          <button type="button" data-testid="clip-edit" onclick={startEdit} title="编辑正文">编辑</button>
        {/if}
        {#if item.kind === "image" && !masked}
          <button type="button" data-testid="clip-image-save" onclick={() => onsave(item)} title="把原图另存到目录">另存</button>
        {/if}
        <button type="button" data-testid="clip-secret-toggle" onclick={() => onsecret?.(item)} title="敏感内容默认掩码；复制 / 粘贴仍输出原文">{item.secret ? "取消敏感" : "标为敏感"}</button>
        <button type="button" class="danger" onclick={() => ondelete(item)}>删除</button>
      {/if}
    </div>
  {:else}
    <p class="dempty">选中一条查看详情</p>
  {/if}
</section>

<style>
  /* 底部常驻详情：--raised 浮层（12px 圆角 + hairline + shadow-pop），不再是吸底白条。 */
  .detail {
    --detail-h: 124px;
    flex: 0 0 var(--detail-h);
    height: var(--detail-h);
    min-height: var(--detail-h);
    display: flex;
    flex-direction: column;
    gap: 3px;
    margin: 0 8px 6px;
    padding: 7px 10px 8px;
    border: 1px solid var(--hairline);
    border-radius: var(--r-card);
    background: var(--raised);
    box-shadow: var(--shadow-pop), inset 0 0.5px 0 var(--card-highlight);
    overflow: hidden;
  }

  .detail.empty { justify-content: center; }

  .dempty { margin: 0; text-align: center; font-size: 12px; color: var(--ink-3); }

  .meta {
    flex: 0 0 16px;
    height: 16px;
    display: flex;
    align-items: center;
    gap: 5px;
    font-size: 11.5px;
    color: var(--ink-3);
    white-space: nowrap;
    overflow: hidden;
  }

  .sep { color: color-mix(in srgb, var(--ink) 24%, transparent); }

  .src {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .tag {
    flex: none;
    margin-left: auto;
    padding: 0 5px;
    border-radius: 4px;
    background: var(--warning-tint);
    color: var(--warning);
    font-size: 11px;
    line-height: 16px;
  }

  .tag + .tag { margin-left: 4px; }

  .tag.rich {
    background: var(--accent-tint);
    color: var(--accent-ink);
  }

  .body {
    flex: 1 1 auto;
    min-height: 0;
    overflow-y: auto;
    overflow-x: hidden;
    overscroll-behavior: contain;
    scrollbar-width: thin;
    scrollbar-color: transparent transparent;
  }

  .body:hover { scrollbar-color: color-mix(in srgb, var(--ink-3) 42%, transparent) transparent; }
  .body::-webkit-scrollbar { width: 5px; }
  .body::-webkit-scrollbar-thumb { border-radius: 3px; background: transparent; }
  .body:hover::-webkit-scrollbar-thumb { background: color-mix(in srgb, var(--ink-3) 42%, transparent); }

  .text {
    margin: 0;
    color: var(--ink-2);
    font: inherit;
    font-size: 12.5px;
    line-height: 1.45;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    user-select: text;
    cursor: text;
  }

  .image { display: flex; align-items: center; gap: 8px; min-width: 0; }

  .thumb {
    flex: 0 0 auto;
    max-width: 104px;
    height: 44px;
    width: auto;
    object-fit: cover;
    border-radius: 6px;
    border: 1px solid var(--hairline);
    background: var(--fill);
  }

  .thumb.missing {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 96px;
    font-size: 11px;
    color: var(--ink-3);
    text-align: center;
  }

  .image-meta {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
    font-size: 11.5px;
    color: var(--ink-2);
  }

  .image-meta strong { font-size: 12.5px; font-variant-numeric: tabular-nums; }

  .muted {
    color: var(--ink-3);
    font-size: 11.5px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .ocr {
    margin-top: 4px;
    padding-top: 4px;
    border-top: 1px dashed var(--hairline);
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .ocr-head {
    position: sticky;
    top: 0;
    z-index: 1;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    padding: 1px 2px;
    margin: 0 -2px;
    border-radius: 4px;
    background: var(--raised);
  }

  .ocr-title {
    font-size: 11.5px;
    font-weight: 600;
    color: var(--ink-3);
    letter-spacing: 0.02em;
  }

  .ocr-copy {
    appearance: none;
    height: 22px;
    border: 1px solid var(--hairline);
    background: var(--control);
    color: var(--ink-2);
    font: inherit;
    font-size: 11.5px;
    line-height: 20px;
    padding: 0 8px;
    border-radius: 6px;
    cursor: pointer;
  }

  .ocr-copy:hover { color: var(--ink); border-color: var(--hairline-strong); }

  .ocr-text {
    margin: 0;
    color: var(--ink-2);
    font: inherit;
    font-size: 12px;
    line-height: 1.45;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    user-select: text;
    cursor: text;
  }

  .paths {
    margin: 0;
    padding: 0;
    list-style: none;
    font-family: var(--font-mono);
    font-size: 11.5px;
    line-height: 1.55;
    color: var(--ink-2);
    user-select: text;
    cursor: text;
  }

  .paths li {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  /* 操作行：26px 高、12px 字；按钮多时在条内横向滚动而不挤字号或换行。 */
  .actions {
    flex: 0 0 auto;
    display: flex;
    justify-content: safe flex-end;
    gap: 4px;
    overflow-x: auto;
    scrollbar-width: none;
  }

  .actions::-webkit-scrollbar { display: none; }

  .actions button {
    appearance: none;
    flex: 0 0 auto;
    height: 26px;
    border: 1px solid var(--hairline);
    background: var(--control);
    color: var(--ink-2);
    font: inherit;
    font-size: 12px;
    line-height: 24px;
    padding: 0 8px;
    border-radius: var(--r-control);
    cursor: pointer;
    white-space: nowrap;
    transition: color var(--dur-fast) var(--ease), border-color var(--dur-fast) var(--ease), background var(--dur-fast) var(--ease);
  }

  .actions button:hover:not(:disabled) { color: var(--ink); border-color: var(--hairline-strong); }

  .actions button:disabled {
    opacity: 0.45;
    cursor: default;
  }

  .actions button:disabled:hover {
    color: var(--ink-2);
    border-color: var(--hairline);
  }

  .actions button.primary {
    color: var(--on-accent);
    background: var(--accent);
    border-color: transparent;
    font-weight: 600;
    box-shadow: var(--shadow-control);
  }

  .actions button.primary:hover:not(:disabled) {
    color: var(--on-accent);
    background: var(--accent-hover);
    border-color: transparent;
  }

  .actions button.danger:hover:not(:disabled) {
    color: var(--danger);
    border-color: color-mix(in srgb, var(--danger) 40%, var(--hairline));
  }

  .actions button:focus-visible {
    outline: 2px solid color-mix(in srgb, var(--accent) 55%, transparent);
    outline-offset: 1px;
  }

  /* 编辑态临时增高，给 textarea 留出可读空间（列表相应变短）。 */
  .detail.editing { --detail-h: 196px; }

  /* 有 OCR 时增高详情条：「图片文字」标题/按钮与正文同屏；长文本在 body 内滚动，标题吸顶。 */
  .detail.has-ocr { --detail-h: 180px; }

  .editor {
    width: 100%;
    height: 100%;
    box-sizing: border-box;
    resize: none;
    padding: 6px 8px;
    border: 1px solid color-mix(in srgb, var(--accent) 36%, var(--hairline));
    border-radius: 7px;
    background: var(--control);
    color: var(--ink);
    font: inherit;
    font-size: 12.5px;
    line-height: 1.45;
  }

  .editor:focus {
    outline: 0;
    border-color: color-mix(in srgb, var(--accent) 55%, var(--hairline));
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--accent) 12%, transparent);
  }

  .edit-error {
    margin-right: auto;
    align-self: center;
    font-size: 11.5px;
    color: var(--danger);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .tag.edited {
    background: var(--fill);
    color: var(--ink-3);
  }

  .tag.secret {
    background: var(--danger-tint);
    color: var(--danger);
  }

  .secret-mask {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 32px;
    padding: 0 2px;
  }

  .secret-mask-text {
    font-size: 13px;
    letter-spacing: 0.08em;
    color: var(--ink-2);
    font-variant-numeric: tabular-nums;
  }

  /* 链接卡片压平：站点 / 标题 / URL 直接排在浮层底上，不再框套框。 */
  .link-card {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    padding: 1px 2px;
  }

  .link-image {
    flex: 0 0 auto;
    width: 48px;
    height: 40px;
    object-fit: cover;
    border-radius: 6px;
    border: 1px solid var(--hairline);
    background: var(--fill);
  }

  .link-info {
    flex: 1 1 auto;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }

  .link-site {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
    font-size: 11.5px;
    line-height: 15px;
    color: var(--ink-3);
  }

  .link-favicon {
    flex: 0 0 auto;
    width: 12px;
    height: 12px;
    border-radius: 3px;
    object-fit: contain;
  }

  .link-site-name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .link-title {
    font-size: 13px;
    line-height: 1.3;
    font-weight: 600;
    color: var(--ink);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .link-url {
    font-size: 11.5px;
    line-height: 1.3;
    color: var(--ink-2);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
