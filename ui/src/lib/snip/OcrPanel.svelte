<script lang="ts">
  /** OCR 结果面板（M11.1/M11.2 UI 接线 + M16.4 单行 / 倍率 / 二维码 / 连续识别）：
   * 文本块列表 + 全选 / 单块复制 + 贴图 + 返回标注 + 隐私候选一键马赛克。 */
  import {
    OCR_HISTORY_LIMIT,
    categoryLabel,
    formatConfidence,
    maskSecret,
    resultBarcodes,
    symbologyLabel,
    type OcrFlowState,
  } from "./ocr";

  interface Props {
    ocr: OcrFlowState;
    applied: boolean;
    onCopyAll: () => void;
    onCopyBlock: (text: string) => void;
    onCopyText: (text: string) => void;
    onPin: () => void;
    onEdit: () => void;
    onApplyMosaic: () => void;
    onClose: () => void;
    onSetOptions: (patch: { scale?: 1 | 2; singleLine?: boolean }) => void;
    onToggleContinuous: () => void;
    onReselect: () => void;
    /** dev mock 原型 parity 锚点。 */
    anchors?: Record<string, string>;
  }

  let {
    ocr,
    applied,
    onCopyAll,
    onCopyBlock,
    onCopyText,
    onPin,
    onEdit,
    onApplyMosaic,
    onClose,
    onSetOptions,
    onToggleContinuous,
    onReselect,
    anchors,
  }: Props = $props();

  // 一键全部马赛克需要二次确认（用户确认后才写入标注）。
  let confirming = $state(false);

  $effect(() => {
    // 新一次识别结果 / 面板重开 → 回到未确认态。
    void ocr.result;
    confirming = false;
  });

  const result = $derived(ocr.result);
  const blocks = $derived(result?.blocks ?? []);
  /** M23 B8：OCR 正文 = 文本块正文（不含标题/计数/按钮等 UI 文本）。 */
  const bodyText = $derived(blocks.map((block) => block.text).join("\n"));
  const barcodes = $derived(resultBarcodes(result));
  const candidates = $derived(result?.candidates ?? []);
  const empty = $derived(
    ocr.phase === "done" && !!result && blocks.length === 0 && barcodes.length === 0,
  );
  const visibleCandidates = $derived(candidates.slice(0, 8));
  /** 历史按最新在前展示；当前结果在主体区完整呈现，列表只在多于 1 次时出现。 */
  const history = $derived([...ocr.history].reverse());
</script>

<div
  class="ocr-panel"
  role="dialog"
  tabindex="-1"
  aria-label="OCR 识别结果"
  onpointerdown={(event) => event.stopPropagation()}
  data-od-id={anchors?.ocrPanel}
>
  <header class="ocr-head" data-od-id={anchors?.ocrHead}>
    <div class="ocr-title">
      <span class="ocr-mark"></span>
      <span>识别文字</span>
      <span class="ocr-local">本地 Vision</span>
    </div>
    <button type="button" class="ocr-close" title="关闭（Esc）" aria-label="关闭 OCR 结果" onclick={onClose}>×</button>
  </header>
  <!-- M23 B8：⌘A 只选正文；隐藏镜像是全选/复制的唯一正文文本节点，不含 header/footer/按钮/计数。 -->
  <div data-ocr-text-source aria-hidden="true" style="position:absolute;width:1px;height:1px;overflow:hidden;opacity:0;pointer-events:none;white-space:pre-wrap">{bodyText}</div>

  <div class="ocr-running" hidden={ocr.phase !== "running"} data-od-id={anchors?.ocrRunning}>
    <span class="ocr-spinner"></span>
    正在识别选区…
  </div>
  <div class="ocr-error" hidden={ocr.phase !== "error"} data-od-id={anchors?.ocrError}>{ocr.message || "识别失败"}</div>
  {#if ocr.phase === "error"}
    <div class="ocr-actions">
      <button type="button" class="ocr-btn" onclick={onReselect}>重新选择</button>
      <button type="button" class="ocr-btn" onclick={onClose}>关闭</button>
    </div>
    {#if ocr.reselect}
      <div class="ocr-reselect-hint">拖选新区域继续识别 · Esc 取消</div>
    {/if}
  {/if}
  {#if ocr.phase !== "running" && ocr.phase !== "error" && result}
    <div class="ocr-body" data-od-id={anchors?.ocrBody}>
      <div class="ocr-summary">
        <span class="ocr-strong">{blocks.length} 个文本块</span>
        <span class="ocr-dim">{result.width}×{result.height}px</span>
        {#if barcodes.length > 0}
          <span class="ocr-badge qr">{barcodes.length} 个二维码/条码</span>
        {/if}
        {#if candidates.length > 0}
          <span class="ocr-badge">{candidates.length} 个隐私候选</span>
        {/if}
      </div>

      <div class="ocr-tools">
        <button
          type="button"
          class="ocr-chip"
          class:on={ocr.options.singleLine}
          aria-pressed={ocr.options.singleLine}
          title="把结果合并成一行（不改逐块列表）"
          onclick={() => onSetOptions({ singleLine: !ocr.options.singleLine })}
        >单行</button>
        <span class="ocr-seg" role="group" aria-label="识别倍率">
          <button
            type="button"
            class="ocr-chip"
            class:on={ocr.options.scale === 1}
            aria-pressed={ocr.options.scale === 1}
            onclick={() => onSetOptions({ scale: 1 })}
          >1x</button>
          <button
            type="button"
            class="ocr-chip"
            class:on={ocr.options.scale === 2}
            aria-pressed={ocr.options.scale === 2}
            title="原图放大 2 倍再识别（提升小字识别）"
            onclick={() => onSetOptions({ scale: 2 })}
          >2x</button>
        </span>
        <button
          type="button"
          class="ocr-chip"
          class:on={ocr.continuous}
          aria-pressed={ocr.continuous}
          title="识别完成后不锁定画布，可直接拖选下一块"
          onclick={onToggleContinuous}
        >连续识别</button>
        {#if !ocr.reselect}
          <button type="button" class="ocr-btn" onclick={onReselect}>重新选择</button>
        {/if}
      </div>
      {#if ocr.reselect}
        <div class="ocr-reselect-hint">拖选新区域继续识别 · Esc 取消</div>
      {:else if ocr.continuous}
        <div class="ocr-tip">连续识别已开启：识别完成后直接拖选下一块</div>
      {/if}

      {#if empty}
        <div class="ocr-empty">{ocr.message || "没有识别到文字"}</div>
      {:else}
        <div class="ocr-actions">
          <button type="button" class="ocr-btn primary" onclick={onCopyAll}>全选复制</button>
          <button type="button" class="ocr-btn" onclick={onPin}>贴图结果</button>
          <button type="button" class="ocr-btn" onclick={onEdit}>返回标注</button>
        </div>
      {/if}

      {#if barcodes.length > 0}
        <section class="ocr-barcodes" aria-label="二维码与条码">
          <div class="ocr-section-head">
            <span>二维码 / 条码</span>
            <span class="ocr-dim">点复制取原始内容</span>
          </div>
          {#each barcodes as code, index (index)}
            <div class="ocr-barcode">
              <span class="ocr-barcode-kind">{symbologyLabel(code.symbology)}</span>
              <span class="ocr-barcode-payload" title={code.payload}>{code.payload}</span>
              <button
                type="button"
                class="ocr-copy"
                title="复制二维码 / 条码内容"
                onclick={() => onCopyText(code.payload)}
              >复制</button>
            </div>
          {/each}
        </section>
      {/if}

      {#if candidates.length > 0}
        <section class="ocr-privacy" aria-label="隐私打码候选">
          <div class="ocr-privacy-head">
            <span>{candidates.length} 个隐私候选</span>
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

      {#if history.length > 1}
        <section class="ocr-history" aria-label="最近识别">
          <div class="ocr-section-head">
            <span>最近识别</span>
            <span class="ocr-dim">最近 {history.length}/{OCR_HISTORY_LIMIT} 条</span>
          </div>
          <div class="ocr-history-list">
            {#each history as item (item.id)}
              <div class="ocr-history-item" class:current={item.id === ocr.runId}>
                <span class="ocr-history-id">#{item.id}</span>
                <span class="ocr-history-text" title={item.result.text}>
                  {item.result.text.trim() || `${resultBarcodes(item.result).length} 个二维码/条码`}
                </span>
                {#if item.id === ocr.runId}
                  <span class="ocr-history-tag">当前</span>
                {:else if item.result.text.trim()}
                  <button
                    type="button"
                    class="ocr-copy"
                    title="复制该次结果"
                    onclick={() => onCopyText(item.result.text)}
                  >复制</button>
                {/if}
              </div>
            {/each}
          </div>
        </section>
      {/if}
    </div>
    <footer class="ocr-foot">
      <span class="ocr-keys">
        <span><kbd>⌘C</kbd> 复制全部（选中文本时复制选中）</span>
        <span><kbd>⌘A</kbd> 全选文本</span>
        <span><kbd>↵</kbd> 确认 / 复制</span>
        <span><kbd>Esc</kbd> 只关面板</span>
      </span>
      <span>{result.text.length} 字</span>
    </footer>
  {/if}
</div>
