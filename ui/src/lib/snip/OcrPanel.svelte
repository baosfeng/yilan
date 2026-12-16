<script lang="ts">
  /** OCR 结果面板（M11.1/M11.2 UI 接线）：文本块列表 + 全选 / 单块复制 + 贴图 + 返回标注 + 隐私候选一键马赛克。 */
  import { categoryLabel, formatConfidence, maskSecret, type OcrState } from "./ocr";

  interface Props {
    ocr: OcrState;
    applied: boolean;
    onCopyAll: () => void;
    onCopyBlock: (text: string) => void;
    onPin: () => void;
    onEdit: () => void;
    onApplyMosaic: () => void;
    onClose: () => void;
  }

  let { ocr, applied, onCopyAll, onCopyBlock, onPin, onEdit, onApplyMosaic, onClose }: Props =
    $props();

  // 一键全部马赛克需要二次确认（用户确认后才写入标注）。
  let confirming = $state(false);

  $effect(() => {
    // 新一次识别结果 / 面板重开 → 回到未确认态。
    void ocr.result;
    confirming = false;
  });

  const result = $derived(ocr.result);
  const blocks = $derived(result?.blocks ?? []);
  const candidates = $derived(result?.candidates ?? []);
  const empty = $derived(ocr.phase === "done" && !!result && blocks.length === 0);
  const visibleCandidates = $derived(candidates.slice(0, 8));
</script>

<div
  class="ocr-panel"
  role="dialog"
  tabindex="-1"
  aria-label="OCR 识别结果"
  onpointerdown={(event) => event.stopPropagation()}
>
  <header class="ocr-head">
    <div class="ocr-title">
      <span class="ocr-mark"></span>
      <span>识别文字</span>
      <span class="ocr-local">本地 Vision</span>
    </div>
    <button type="button" class="ocr-close" title="关闭（Esc）" aria-label="关闭 OCR 结果" onclick={onClose}>×</button>
  </header>

  {#if ocr.phase === "running"}
    <div class="ocr-running">
      <span class="ocr-spinner"></span>
      正在识别选区…
    </div>
  {:else if ocr.phase === "error"}
    <div class="ocr-error">{ocr.message || "识别失败"}</div>
    <div class="ocr-actions">
      <button type="button" class="ocr-btn" onclick={onClose}>关闭</button>
    </div>
  {:else if result}
    <div class="ocr-summary">
      <span class="ocr-strong">{blocks.length} 个文本块</span>
      <span class="ocr-dim">{result.width}×{result.height}px</span>
      {#if candidates.length > 0}
        <span class="ocr-badge">{candidates.length} 个隐私候选</span>
      {/if}
    </div>

    {#if empty}
      <div class="ocr-empty">{ocr.message || "没有识别到文字"}</div>
    {:else}
      <div class="ocr-actions">
        <button type="button" class="ocr-btn primary" onclick={onCopyAll}>全选复制</button>
        <button type="button" class="ocr-btn" onclick={onPin}>贴图结果</button>
        <button type="button" class="ocr-btn" onclick={onEdit}>返回标注</button>
      </div>
    {/if}

    {#if candidates.length > 0}
      <section class="ocr-privacy" aria-label="隐私打码候选">
        <div class="ocr-privacy-head">
          <span>隐私候选</span>
          <span class="ocr-dim">块级框 · 可一键全部打码</span>
        </div>
        <div class="ocr-cands">
          {#each visibleCandidates as item, index (index)}
            <span class="ocr-cand" title={item.text}>
              {categoryLabel(item.category)} {maskSecret(item.text)}
            </span>
          {/each}
          {#if candidates.length > visibleCandidates.length}
            <span class="ocr-dim">+{candidates.length - visibleCandidates.length}</span>
          {/if}
        </div>
        {#if applied}
          <div class="ocr-applied">已应用马赛克 · 可撤销（⌘Z）</div>
        {:else if confirming}
          <div class="ocr-confirm">
            <span class="ocr-warn">确认对 {candidates.length} 个候选块应用马赛克？</span>
            <button
              type="button"
              class="ocr-btn danger"
              onclick={() => {
                confirming = false;
                onApplyMosaic();
              }}
            >确认应用</button>
            <button type="button" class="ocr-btn" onclick={() => (confirming = false)}>取消</button>
          </div>
        {:else}
          <button type="button" class="ocr-btn danger wide" onclick={() => (confirming = true)}>
            全部马赛克（{candidates.length}）
          </button>
        {/if}
      </section>
    {/if}

    <div class="ocr-blocks" tabindex="-1">
      {#each blocks as block, index (index)}
        <div class="ocr-block">
          <div class="ocr-block-meta">
            <span class="ocr-line">#{block.line + 1}</span>
            <span class="ocr-dim">{formatConfidence(block.confidence)}</span>
          </div>
          <div class="ocr-block-text">{block.text}</div>
          <button type="button" class="ocr-copy" title="复制本块" onclick={() => onCopyBlock(block.text)}>复制</button>
        </div>
      {:else}
        <div class="ocr-empty">没有识别到文字</div>
      {/each}
    </div>

    <footer class="ocr-foot">
      <span>Esc 关闭</span>
      <span>{result.text.length} 字</span>
    </footer>
  {/if}
</div>

<style>
  .ocr-panel {
    position: absolute;
    top: 16px;
    right: 16px;
    z-index: 9;
    width: 340px;
    max-height: calc(100vh - 32px);
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px 12px 8px;
    border-radius: 14px;
    background: rgba(20, 20, 24, 0.95);
    border: 1px solid rgba(255, 255, 255, 0.14);
    box-shadow: 0 18px 44px rgba(0, 0, 0, 0.5);
    backdrop-filter: blur(18px) saturate(160%);
    color: #f5f5f7;
    font-size: 11px;
    line-height: 1.4;
    cursor: default;
    user-select: text;
  }

  .ocr-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .ocr-title {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    font-weight: 600;
  }

  .ocr-mark {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: #0a84ff;
    box-shadow: 0 0 0 3px rgba(10, 132, 255, 0.22);
  }

  .ocr-local {
    padding: 1px 6px;
    border-radius: 999px;
    background: rgba(10, 132, 255, 0.18);
    color: #57b0ff;
    font-size: 9px;
    font-weight: 500;
  }

  .ocr-close {
    width: 22px;
    height: 22px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: rgba(245, 245, 247, 0.6);
    font-size: 15px;
    line-height: 1;
    cursor: default;
  }

  .ocr-close:hover { background: rgba(255, 255, 255, 0.12); color: #fff; }

  .ocr-summary {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
    font-size: 10px;
  }

  .ocr-strong { font-weight: 600; }
  .ocr-dim { color: rgba(245, 245, 247, 0.55); }

  .ocr-badge {
    margin-left: auto;
    padding: 1px 6px;
    border-radius: 999px;
    background: rgba(255, 159, 10, 0.18);
    color: #ffb340;
    font-weight: 600;
  }

  .ocr-running {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 10px 2px;
    color: rgba(245, 245, 247, 0.8);
    font-size: 12px;
  }

  .ocr-spinner {
    width: 11px;
    height: 11px;
    border-radius: 50%;
    border: 2px solid rgba(10, 132, 255, 0.28);
    border-top-color: #0a84ff;
    animation: ocr-spin 0.8s linear infinite;
  }

  @keyframes ocr-spin { to { transform: rotate(360deg); } }

  .ocr-error {
    padding: 6px 8px;
    border-radius: 8px;
    background: rgba(255, 69, 58, 0.16);
    color: #ff8a80;
    font-size: 11px;
    word-break: break-word;
    user-select: text;
  }

  .ocr-actions {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }

  .ocr-btn {
    height: 24px;
    padding: 0 10px;
    border: 0;
    border-radius: 6px;
    background: rgba(255, 255, 255, 0.12);
    color: #f5f5f7;
    font: inherit;
    font-size: 11px;
    cursor: default;
  }

  .ocr-btn:hover { background: rgba(255, 255, 255, 0.2); }
  .ocr-btn.primary { background: #0a84ff; color: #fff; }
  .ocr-btn.danger { background: rgba(255, 69, 58, 0.9); color: #fff; }
  .ocr-btn.wide { width: 100%; }

  .ocr-privacy {
    display: flex;
    flex-direction: column;
    gap: 5px;
    padding: 7px 8px;
    border-radius: 9px;
    background: rgba(255, 159, 10, 0.08);
    border: 1px solid rgba(255, 159, 10, 0.22);
  }

  .ocr-privacy-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    font-weight: 600;
    font-size: 11px;
  }

  .ocr-cands { display: flex; flex-wrap: wrap; gap: 4px; }

  .ocr-cand {
    max-width: 100%;
    padding: 1px 6px;
    border-radius: 5px;
    background: rgba(255, 255, 255, 0.08);
    font: 10px/1.5 "SF Mono", ui-monospace, Menlo, monospace;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .ocr-confirm {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 5px;
  }

  .ocr-warn { flex: 1 1 100%; color: #ffb340; font-size: 10px; }
  .ocr-applied { color: #30d158; font-size: 10px; font-weight: 600; }

  .ocr-blocks {
    flex: 1 1 auto;
    min-height: 40px;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding-right: 2px;
  }

  .ocr-block {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: 2px 8px;
    padding: 5px 7px;
    border-radius: 7px;
    background: rgba(255, 255, 255, 0.055);
    align-items: center;
  }

  .ocr-block-meta { display: flex; gap: 5px; align-items: center; font-size: 9px; }
  .ocr-line { color: #57b0ff; font-weight: 600; font-variant-numeric: tabular-nums; }

  .ocr-block-text {
    grid-column: 1;
    font-size: 12px;
    line-height: 1.45;
    word-break: break-word;
    white-space: pre-wrap;
    user-select: text;
  }

  .ocr-copy {
    grid-column: 2;
    grid-row: 1 / span 2;
    height: 22px;
    padding: 0 8px;
    border: 0;
    border-radius: 5px;
    background: rgba(255, 255, 255, 0.1);
    color: #f5f5f7;
    font: inherit;
    font-size: 10px;
    cursor: default;
    align-self: center;
  }

  .ocr-copy:hover { background: rgba(10, 132, 255, 0.6); }

  .ocr-empty {
    padding: 10px 2px;
    color: rgba(245, 245, 247, 0.55);
    font-size: 11px;
    text-align: center;
  }

  .ocr-foot {
    display: flex;
    justify-content: space-between;
    gap: 8px;
    padding-top: 2px;
    border-top: 1px solid rgba(255, 255, 255, 0.08);
    color: rgba(245, 245, 247, 0.45);
    font-size: 9px;
  }
</style>
