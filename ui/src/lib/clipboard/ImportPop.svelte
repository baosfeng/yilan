<script lang="ts">
  import type { ClipExportResult, ClipImportPreview, ClipImportResult } from "./types";

  let {
    preview = null,
    busy = false,
    progress = 0,
    result = null,
    onClose,
    onCancel,
    onConfirm,
    onReveal,
    onResultClose,
    aid = () => undefined,
  }: {
    preview?: ClipImportPreview | null;
    busy?: boolean;
    progress?: number;
    result?: ClipImportResult | ClipExportResult | null;
    onClose: () => void;
    onCancel: () => void;
    onConfirm: () => void;
    onReveal: (path: string) => void;
    onResultClose: () => void;
    aid?: (name: string) => string | undefined;
  } = $props();

  function baseName(path: string): string {
    const parts = path.split(/[\\/]/).filter(Boolean);
    return parts[parts.length - 1] || path || "—";
  }
  const isImport = $derived(!!result && "imported" in result);
  const resultText = $derived.by(() => {
    if (!result) return "";
    if (result.message) return result.message;
    if ("imported" in result) {
      return `已导入 ${result.imported} 条 · 跳过重复 ${result.skipped} 条 · 恢复图片 ${result.images} 张`;
    }
    return `已导出 ${result.items} 条（图片 ${result.images} 张）`;
  });
  const resultPath = $derived.by(() => {
    if (!result) return "";
    if ("imported" in result) return result.backup_path || result.dir || "";
    return result.dir || "";
  });
</script>

<div class="clip-pop clip-pop--import clip-s-import" role="dialog" aria-label="导入剪贴板备份" hidden={!preview || !!result} data-od-id={aid("pop")}>
  <div class="clip-pop-head" data-od-id={aid("pop-head")}>
    <div>
      <h2 class="clip-pop-title"><svg viewBox="0 0 16 16" aria-hidden="true"><path d="M8 2.4v8M4.8 7.4 8 10.6l3.2-3.2M2.8 13.2h10.4"/></svg>导入剪贴板备份</h2>
      <p class="clip-pop-sub">只读校验后写入本地历史 · 导入不会覆盖现有条目</p>
    </div>
    <button type="button" class="clip-pop-close" aria-label="关闭导入" disabled={busy} onclick={onClose}>×</button>
  </div>
  {#if preview}
  <div class="clip-pop-body" data-od-id={aid("pop-body")}>
    <div class="clip-s-pkg">
      <span class="clip-s-pkg-ico"><svg viewBox="0 0 16 16" aria-hidden="true"><path d="M2.6 5.4 8 2.6l5.4 2.8v5.2L8 13.4l-5.4-2.8z"/><path d="M2.6 5.4 8 8.2l5.4-2.8M8 8.2v5.2"/></svg></span>
      <div class="clip-s-pkg-main"><b title={preview.dir}>{baseName(preview.dir)}</b><span>备份包目录</span></div>
      <span class="clip-s-pkg-count">{preview.items} 条</span>
    </div>
    <dl class="clip-import-dl">
      <div class="clip-import-row"><dt>导入包路径</dt><dd class="clip-import-path">{preview.dir || "—"}</dd></div>
      <div class="clip-import-row"><dt>包含条目</dt><dd><span class="clip-import-count">{preview.items} 条</span> · 图片 {preview.images} 张</dd></div>
      <div class="clip-import-row"><dt>导入前自动备份当前历史到</dt><dd class="clip-import-path">{preview.backup_path || "—"}</dd></div>
      <div class="clip-import-row"><dt>重复条目</dt><dd>导入时自动跳过重复条目，其余按原复制时间合并，不覆盖现有条目</dd></div>
    </dl>
    {#if !preview.ok}<p class="clip-error" role="alert"><b>无法读取备份包</b> · {preview.message || "—"}</p>{/if}
    {#if busy}
      <div class="clip-s-prog">
        <div class="clip-s-prog-top"><span>正在校验并写入…</span><b>{Math.round(progress)}%</b></div>
        <div class="clip-s-prog-bar"><i style={`width:${Math.max(4, progress)}%`}></i></div>
      </div>
    {/if}
  </div>
  {/if}
  <div class="clip-pop-foot" data-od-id={aid("pop-foot")}>
    <span class="clip-pop-sub">导入不会覆盖现有条目</span><span class="clip-spring"></span>
    <button type="button" class="clip-btn" disabled={busy} onclick={onCancel}>取消</button>
    <button type="button" class="clip-btn clip-btn--primary" disabled={busy || !preview?.ok} onclick={onConfirm}>开始导入</button>
  </div>
</div>

<div class="clip-pop clip-pop--result clip-s-result" role="status" hidden={!result} data-od-id={aid("result-pop")}>
  <div class="clip-result" class:is-failed={result ? !result.ok : false} hidden={!result} data-od-id={aid("result-card")}>
  {#if result}
    <div class="clip-result-main">
      <span class="clip-result-tag"><svg viewBox="0 0 16 16" aria-hidden="true">{#if result.ok}<path d="m3.4 8.4 3 3 6.2-6.6"/>{:else}<path d="M8 3v7M8 12.2v.2"/>{/if}</svg>{result.ok ? (isImport ? "导入完成" : "导出完成") : isImport ? "导入失败" : "导出失败"}</span>
      <span class="clip-result-text">{resultText}</span>
      <button type="button" class="clip-result-x" aria-label="关闭结果条" onclick={onResultClose}>×</button>
    </div>
    {#if resultPath}
      <div class="clip-result-path"><code title={resultPath}>{resultPath}</code><button type="button" class="clip-result-reveal" onclick={() => onReveal(resultPath)}>在访达中显示</button></div>
    {/if}
  {/if}
  </div>
</div>
