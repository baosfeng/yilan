<script lang="ts">
  import type { ArrowStyle, ToolKind, WatermarkAnchor } from "./types";
  import type { ToolMeta } from "./tools";
  import {
    ARROW_STYLES,
    COLORS,
    FONT_SIZES,
    LINE_WIDTHS,
    SPOTLIGHT_FEATHERS,
    TOOLS,
    WATERMARK_ANCHORS,
    WATERMARK_OPACITIES,
  } from "./tools";

  interface Props {
    tool: ToolKind | null;
    /** 经 `snip.toolbar.actions / order / hidden` 过滤排序后的可见工具（缺省 = 全部 TOOLS）。 */
    tools?: ToolMeta[];
    color: string;
    lineWidth: number;
    fontSize: number;
    arrowStyle: ArrowStyle;
    smooth: boolean;
    hintTier: number;
    canUndo: boolean;
    canRedo: boolean;
    /** 聚光灯羽化（点）。 */
    feather: number;
    /** 水印透明度。 */
    opacity: number;
    watermarkText: string;
    anchor: WatermarkAnchor;
    onTool: (kind: ToolKind | null) => void;
    onColor: (color: string) => void;
    onLineWidth: (width: number) => void;
    onFontSize: (size: number) => void;
    onArrowStyle: (style: ArrowStyle) => void;
    onSmooth: (on: boolean) => void;
    onUndo: () => void;
    onRedo: () => void;
    onClear: () => void;
    onCancel: () => void;
    onCommit: () => void;
    /** M16.1：显式仅复制动作；贴图/历史再标注不传（不显示按钮）。 */
    onCopyOnly?: () => void;
    onCycleHint: () => void;
    onFeather: (value: number) => void;
    onOpacity: (value: number) => void;
    onWatermarkText: (value: string) => void;
    onAnchor: (value: WatermarkAnchor) => void;
    onScroll: () => void;
    onOcr: () => void;
    onUpload: () => void;
    /** M16.4：打开贴纸文件选择器（PNG / JPEG）。 */
    onSticker?: () => void;
    /** M16.4：选择工具下有选中对象时启用复制 / 层级 / 删除。 */
    selected?: boolean;
    onDuplicate?: () => void;
    onRaise?: () => void;
    onLower?: () => void;
    onDelete?: () => void;
    /** 贴图内再标注：隐藏滚动 / 上传入口（那些依赖截图会话）。 */
    pinEdit?: boolean;
    uploading?: boolean;
  }

  let {
    tool,
    tools = TOOLS,
    color,
    lineWidth,
    fontSize,
    arrowStyle,
    smooth,
    hintTier,
    canUndo,
    canRedo,
    onTool,
    onColor,
    onLineWidth,
    onFontSize,
    onArrowStyle,
    onSmooth,
    onUndo,
    onRedo,
    onClear,
    onCancel,
    onCommit,
    onCopyOnly,
    onCycleHint,
    feather,
    opacity,
    watermarkText,
    anchor,
    onFeather,
    onOpacity,
    onWatermarkText,
    onAnchor,
    onScroll,
    onOcr,
    onUpload,
    onSticker,
    selected = false,
    onDuplicate,
    onRaise,
    onLower,
    onDelete,
    pinEdit = false,
    uploading = false,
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
    {#each tools as item (item.kind)}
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
      {#if !COLORS.some((swatch) => swatch.toLowerCase() === color.toLowerCase())}
        <!-- 取色器写入的任意色：不在预设色板里也要能看见当前默认色 -->
        <button
          type="button"
          class="swatch active current"
          style:background={color}
          title={`当前取色 ${color}`}
          aria-label={`当前取色 ${color}`}
          onclick={() => onColor(color)}
        ></button>
      {/if}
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
      {#if onSticker}
        <button type="button" class="action wide" title="添加贴纸（PNG / JPEG，≤ 2 MB）" onclick={onSticker}>贴纸</button>
      {/if}
      {#if !pinEdit}
        <button type="button" class="action wide" title="滚动截图（长截图）" onclick={onScroll}>长截图</button>
        <button type="button" class="action wide" title="识别选区文字（⌘O / 或整屏识别）" onclick={onOcr}>识别</button>
        <button type="button" class="action wide" title="上传截图（upload.json 脚本）" disabled={uploading} onclick={onUpload}>
          {uploading ? "上传中" : "上传"}
        </button>
      {/if}
      <button type="button" class="action" title="撤销（⌘Z）" disabled={!canUndo} onclick={onUndo}>↶</button>
      <button type="button" class="action" title="重做（⌘Y）" disabled={!canRedo} onclick={onRedo}>↷</button>
      <button type="button" class="action" title="清空标注（⌘⇧Z）" disabled={!canUndo && !canRedo} onclick={onClear}>⌫</button>
    </div>
    <div class="spacer"></div>
  </div>

  {#if tool === "arrow"}
    <div class="row options">
      <span class="opt-label">箭头</span>
      {#each ARROW_STYLES as item (item.slug)}
        <button
          type="button"
          class="opt"
          class:active={arrowStyle === item.slug}
          title={`箭头样式：${item.label}`}
          onclick={() => onArrowStyle(item.slug)}
        >{item.label}</button>
      {/each}
    </div>
  {:else if tool === "freehand" || tool === "highlight"}
    <div class="row options">
      <span class="opt-label">平滑</span>
      <button
        type="button"
        class="opt"
        class:active={smooth}
        title="画笔平滑（二次曲线）"
        onclick={() => onSmooth(!smooth)}
      >{smooth ? "开" : "关"}</button>
      <span class="opt-hint">二次曲线平滑笔迹</span>
    </div>
  {:else if tool === "spotlight"}
    <div class="row options">
      <span class="opt-label">羽化</span>
      {#each SPOTLIGHT_FEATHERS as value (value)}
        <button
          type="button"
          class="opt"
          class:active={feather === value}
          title={`羽化 ${value === 0 ? "关" : `${value}pt`}`}
          onclick={() => onFeather(value)}
        >{value === 0 ? "关" : value}</button>
      {/each}
      <span class="opt-hint">区域外压暗</span>
    </div>
  {:else if tool === "watermark"}
    <div class="row options">
      <input
        class="opt-input"
        value={watermarkText}
        placeholder="水印文字"
        aria-label="水印文字"
        onpointerdown={(event) => event.stopPropagation()}
        onkeydown={(event) => event.stopPropagation()}
        oninput={(event) => onWatermarkText(event.currentTarget.value)}
      />
    </div>
    <div class="row options">
      <span class="opt-label">透明度</span>
      {#each WATERMARK_OPACITIES as value (value)}
        <button
          type="button"
          class="opt"
          class:active={Math.abs(opacity - value) < 0.001}
          title={`透明度 ${Math.round(value * 100)}%`}
          onclick={() => onOpacity(value)}
        >{Math.round(value * 100)}%</button>
      {/each}
    </div>
    <div class="row options">
      <span class="opt-label">位置</span>
      <div class="grid" role="group" aria-label="水印九宫格位置">
        {#each WATERMARK_ANCHORS as item (item.anchor)}
          <button
            type="button"
            class="cell"
            class:active={anchor === item.anchor}
            title={item.label}
            aria-label={item.label}
            onclick={() => onAnchor(item.anchor)}
          ></button>
        {/each}
      </div>
    </div>
  {:else if tool === "crop"}
    <div class="row options">
      <span class="opt-hint">拖动选区边框裁剪，标注随之平移</span>
    </div>
  {:else if tool === "select"}
    <div class="row options">
      <span class="opt-label">选中</span>
      <button type="button" class="opt" disabled={!selected} title="复制选中对象（⌘D）" onclick={() => onDuplicate?.()}>复制</button>
      <button type="button" class="opt" disabled={!selected} title="上移一层（⌘]）" onclick={() => onRaise?.()}>上移</button>
      <button type="button" class="opt" disabled={!selected} title="下移一层（⌘[）" onclick={() => onLower?.()}>下移</button>
      <button type="button" class="opt" disabled={!selected} title="删除选中对象（Delete）" onclick={() => onDelete?.()}>删除</button>
      <span class="opt-hint">{selected ? "拖四角缩放 · 双击改字" : "点选标注后可缩放 / 复制 / 层级"}</span>
    </div>
  {/if}

  <div class="row footer">
    <div class="spacer"></div>
    <button type="button" class="text-btn cancel" onclick={onCancel}>取消</button>
    {#if onCopyOnly}
      <button type="button" class="text-btn copy-only" title="仅复制到剪贴板（⌘⇧C）；是否同时保存由「仅复制时同时保存」设置决定" onclick={onCopyOnly}>仅复制</button>
    {/if}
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
    /* M20 入场：140ms opacity + translateY(4px)，无弹跳；keyframes 在 overlay.css（全局，仅覆盖层加载）。 */
    animation: yilan-toolbar-in var(--dur-quick) var(--ease);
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
  .copy-only { background: rgba(255, 255, 255, 0.12); color: #f5f5f7; }
  .confirm { background: #0a84ff; color: #fff; }

  .action.wide { width: auto; padding: 0 7px; font-size: 10px; }
  .footer { gap: 4px; }
  .options { gap: 4px; padding-top: 2px; }
  .opt-label { min-width: 34px; font-size: 10px; color: rgba(255, 255, 255, 0.55); }
  .opt-hint { font-size: 10px; color: rgba(255, 255, 255, 0.45); }

  .opt {
    min-width: 26px;
    height: 20px;
    padding: 0 6px;
    border: 0;
    border-radius: 5px;
    background: rgba(255, 255, 255, 0.08);
    color: inherit;
    font: inherit;
    cursor: default;
  }

  .opt:hover { background: rgba(255, 255, 255, 0.16); }
  .opt.active { background: #0a84ff; color: #fff; }
  .opt:disabled { opacity: 0.32; }

  .opt-input {
    width: 130px;
    height: 20px;
    padding: 0 6px;
    border: 1px solid rgba(255, 255, 255, 0.2);
    border-radius: 5px;
    background: rgba(0, 0, 0, 0.35);
    color: inherit;
    font: inherit;
    outline: none;
  }

  .grid { display: grid; grid-template-columns: repeat(3, 14px); gap: 2px; }

  .cell {
    width: 14px;
    height: 11px;
    padding: 0;
    border: 1px solid rgba(255, 255, 255, 0.35);
    border-radius: 2px;
    background: transparent;
    cursor: default;
  }

  .cell.active { background: #0a84ff; border-color: #0a84ff; }
</style>
