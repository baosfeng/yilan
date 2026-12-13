<script lang="ts">
  import type { ToolKind } from "./types";
  import { COLORS, FONT_SIZES, LINE_WIDTHS, TOOLS } from "./tools";

  interface Props {
    tool: ToolKind | null;
    color: string;
    lineWidth: number;
    fontSize: number;
    hintTier: number;
    canUndo: boolean;
    canRedo: boolean;
    onTool: (kind: ToolKind | null) => void;
    onColor: (color: string) => void;
    onLineWidth: (width: number) => void;
    onFontSize: (size: number) => void;
    onUndo: () => void;
    onRedo: () => void;
    onClear: () => void;
    onCancel: () => void;
    onCommit: () => void;
    onCycleHint: () => void;
  }

  let {
    tool,
    color,
    lineWidth,
    fontSize,
    hintTier,
    canUndo,
    canRedo,
    onTool,
    onColor,
    onLineWidth,
    onFontSize,
    onUndo,
    onRedo,
    onClear,
    onCancel,
    onCommit,
    onCycleHint,
  }: Props = $props();

  const showLabels = $derived(hintTier === 0);
  const showTitles = $derived(hintTier < 2);
  const hintText = $derived(["图标 + 文字", "仅图标 + 悬停提示", "仅图标"][hintTier] ?? "");
</script>

<div
  class="toolbar"
  role="toolbar"
  tabindex="-1"
  aria-label="截图标注工具条"
  onpointerdown={(event) => event.stopPropagation()}
>
  <div class="row tools">
    {#each TOOLS as item (item.kind)}
      <button
        type="button"
        class="tool"
        class:active={tool === item.kind}
        title={showTitles ? `${item.label}（${item.key.toUpperCase()}）` : ""}
        onclick={() => onTool(tool === item.kind ? null : item.kind)}
      >
        <svg viewBox="0 0 24 24" width="17" height="17" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">
          <path d={item.icon} />
        </svg>
        {#if showLabels}<span class="label">{item.label}</span>{/if}
      </button>
    {/each}
    <button
      type="button"
      class="hint-toggle"
      title="切换提示档：{hintText}"
      onclick={onCycleHint}
    >Aa</button>
  </div>

  <div class="row styles">
    <div class="group colors">
      {#each COLORS as swatch (swatch)}
        <button
          type="button"
          class="swatch"
          class:active={color.toLowerCase() === swatch.toLowerCase()}
          style:background={swatch}
          title={swatch}
          aria-label={`颜色 ${swatch}`}
          onclick={() => onColor(swatch)}
        ></button>
      {/each}
    </div>
    <div class="divider"></div>
    <div class="group">
      {#each LINE_WIDTHS as width (width)}
        <button
          type="button"
          class="width"
          class:active={lineWidth === width}
          title="线宽 {width}"
          onclick={() => onLineWidth(width)}
        >
          <span class="bar" style:height={`${width}px`}></span>
        </button>
      {/each}
    </div>
    <div class="divider"></div>
    <div class="group">
      {#each FONT_SIZES as size (size)}
        <button
          type="button"
          class="font"
          class:active={fontSize === size}
          title="字号 {size}"
          onclick={() => onFontSize(size)}
        >{size}</button>
      {/each}
    </div>
    <div class="divider"></div>
    <div class="group actions">
      <button type="button" class="action" title="撤销（⌘Z）" disabled={!canUndo} onclick={onUndo}>↶</button>
      <button type="button" class="action" title="重做（⌘Y）" disabled={!canRedo} onclick={onRedo}>↷</button>
      <button type="button" class="action" title="清空标注（⌘⇧Z）" disabled={!canUndo && !canRedo} onclick={onClear}>⌫</button>
    </div>
    <div class="spacer"></div>
    <button type="button" class="text-btn cancel" onclick={onCancel}>取消</button>
    <button type="button" class="text-btn confirm" onclick={onCommit}>完成</button>
  </div>
</div>

<style>
  .toolbar {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 6px;
    border-radius: 12px;
    background: rgba(28, 28, 30, 0.92);
    border: 1px solid rgba(255, 255, 255, 0.12);
    box-shadow: 0 12px 32px rgba(0, 0, 0, 0.42);
    color: #f5f5f7;
    font-size: 11px;
    backdrop-filter: blur(18px) saturate(160%);
    user-select: none;
    width: max-content;
  }

  .row {
    display: flex;
    align-items: center;
    gap: 3px;
  }

  .tool {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 1px;
    min-width: 34px;
    height: 30px;
    padding: 0 5px;
    border: 0;
    border-radius: 7px;
    background: transparent;
    color: inherit;
    font: inherit;
    cursor: default;
  }

  .tool:hover { background: rgba(255, 255, 255, 0.1); }
  .tool.active { background: #0a84ff; color: #fff; }
  .label { font-size: 9px; line-height: 1; opacity: 0.85; }

  .hint-toggle {
    margin-left: 2px;
    width: 26px;
    height: 30px;
    border: 0;
    border-radius: 7px;
    background: transparent;
    color: rgba(255, 255, 255, 0.55);
    font: 600 11px/1 inherit;
    cursor: default;
  }

  .hint-toggle:hover { background: rgba(255, 255, 255, 0.1); }

  .styles { gap: 2px; }
  .group { display: flex; align-items: center; gap: 2px; }
  .divider { width: 1px; height: 16px; margin: 0 4px; background: rgba(255, 255, 255, 0.14); }
  .spacer { flex: 1 1 auto; min-width: 8px; }

  .swatch {
    width: 15px;
    height: 15px;
    border-radius: 50%;
    border: 1px solid rgba(255, 255, 255, 0.28);
    padding: 0;
    cursor: default;
  }

  .swatch.active { box-shadow: 0 0 0 2px #0a84ff; }

  .width,
  .font,
  .action {
    min-width: 24px;
    height: 22px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: inherit;
    font: inherit;
    cursor: default;
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }

  .width:hover,
  .font:hover,
  .action:hover { background: rgba(255, 255, 255, 0.1); }
  .width.active, .font.active { background: rgba(255, 255, 255, 0.18); }
  .action:disabled { opacity: 0.32; }

  .bar {
    display: block;
    width: 13px;
    border-radius: 2px;
    background: currentColor;
  }

  .text-btn {
    height: 22px;
    padding: 0 9px;
    border: 0;
    border-radius: 6px;
    font: inherit;
    cursor: default;
  }

  .cancel { background: rgba(255, 255, 255, 0.12); color: #f5f5f7; }
  .confirm { background: #0a84ff; color: #fff; }
</style>
