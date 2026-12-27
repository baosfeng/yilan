<script lang="ts">
  /** 截图标注工具条：主条只放高频工具，长尾工具与附加动作收进「更多」，不常驻键位字母徽标。 */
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
    tools?: ToolMeta[];
    color: string;
    lineWidth: number;
    fontSize: number;
    arrowStyle: ArrowStyle;
    smooth: boolean;
    hintTier: number;
    canUndo: boolean;
    canRedo: boolean;
    feather: number;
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
    onCopyOnly?: () => void;
    onCycleHint: () => void;
    onFeather: (value: number) => void;
    onOpacity: (value: number) => void;
    onWatermarkText: (value: string) => void;
    onAnchor: (value: WatermarkAnchor) => void;
    onScroll: () => void;
    onOcr: () => void;
    onUpload: () => void;
    onSticker?: () => void;
    selected?: boolean;
    onDuplicate?: () => void;
    onRaise?: () => void;
    onLower?: () => void;
    onDelete?: () => void;
    pinEdit?: boolean;
    uploading?: boolean;
    anchors?: Record<string, string>;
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
    anchors,
  }: Props = $props();

  const hintText = $derived(["图标 + 文字", "仅图标 + 悬停提示", "仅图标"][hintTier] ?? "");
  const presetColor = $derived(COLORS.some((swatch) => swatch.toLowerCase() === color.toLowerCase()));
  let confirmingClear = $state(false);
  let moreOpen = $state(false);
  /** 主条只放高频 8 个工具；其余进「更多」菜单。 */
  const PRIMARY_KINDS: ToolKind[] = ["select", "rectangle", "ellipse", "arrow", "freehand", "text", "number", "mosaic"];
  const primaryTools = $derived(tools.filter((item) => PRIMARY_KINDS.includes(item.kind)));
  const moreTools = $derived(tools.filter((item) => !PRIMARY_KINDS.includes(item.kind)));
  const needsLineWidth = $derived(tool !== null && !["text", "number", "watermark", "bubble", "select"].includes(tool));
  const needsFontSize = $derived(tool !== null && ["text", "number", "watermark", "bubble"].includes(tool));
</script>

<div
  class={`snip-toolbar tier-${hintTier}`}
  role="toolbar"
  tabindex="-1"
  aria-label="截图标注工具条"
  onpointerdown={(event) => event.stopPropagation()}
  data-od-id={anchors?.toolbar}
>
  <div class="tb-row tb-tools">
    {#each primaryTools as item (item.kind)}
      <button
        type="button"
        class="tb-tool"
        class:active={tool === item.kind}
        title={`${item.label}（${item.key.toUpperCase()}）`}
        aria-pressed={tool === item.kind}
        data-od-id={item.kind === "rectangle" ? anchors?.toolRect : item.kind === "arrow" ? anchors?.toolArrow : item.kind === "text" ? anchors?.toolText : undefined}
        onclick={() => { onTool(tool === item.kind ? null : item.kind); moreOpen = false; }}
      >
        <svg viewBox="0 0 24 24" aria-hidden="true"><path d={item.icon} /></svg>
        <span class="lb">{item.label}</span>
      </button>
    {/each}
    <button
      type="button"
      class="tb-more-btn"
      class:active={moreOpen || moreTools.some((item) => tool === item.kind)}
      aria-expanded={moreOpen}
      aria-haspopup="menu"
      title="更多工具与操作"
      onclick={() => (moreOpen = !moreOpen)}
    >更多 ▾</button>
  </div>

  {#if moreOpen}
    <div class="tb-more-panel" role="menu" aria-label="更多工具与操作">
      {#if moreTools.length > 0}
        <div class="tb-more-grid">
          {#each moreTools as item (item.kind)}
            <button
              type="button"
              class="tb-more-item"
              class:active={tool === item.kind}
              role="menuitem"
              title={`${item.label}（${item.key.toUpperCase()}）`}
              onclick={() => { onTool(tool === item.kind ? null : item.kind); moreOpen = false; }}
            >
              <svg viewBox="0 0 24 24" aria-hidden="true"><path d={item.icon} /></svg>
              <span>{item.label}</span>
            </button>
          {/each}
        </div>
      {/if}
      <div class="tb-more-actions">
        {#if onSticker}
          <button type="button" role="menuitem" title="添加贴纸（⌘I）" onclick={() => { moreOpen = false; onSticker(); }}>贴纸</button>
        {/if}
        {#if !pinEdit}
          <button type="button" role="menuitem" title="滚动截图（⌘L）" onclick={() => { moreOpen = false; onScroll(); }}>长截图</button>
          <button type="button" role="menuitem" title="识别选区文字（⌘O）" onclick={() => { moreOpen = false; onOcr(); }}>识别文字</button>
          <button type="button" role="menuitem" title="上传截图（⌘U）" disabled={uploading} onclick={() => { moreOpen = false; onUpload(); }}>{uploading ? "上传中" : "上传"}</button>
        {/if}
        {#if confirmingClear}
          <button type="button" role="menuitem" onclick={() => { confirmingClear = false; moreOpen = false; onClear(); }}>确认清空</button>
          <button type="button" role="menuitem" onclick={() => (confirmingClear = false)}>保留</button>
        {:else}
          <button type="button" role="menuitem" disabled={!canUndo && !canRedo} title="清空标注（⌘⌫）" onclick={() => (confirmingClear = true)}>清空标注</button>
        {/if}
        <button type="button" role="menuitem" title="切换工具按钮标签样式" onclick={() => onCycleHint()}>标签：{hintText}</button>
      </div>
    </div>
  {/if}

  <div class="tb-row tb-styles">
    <div class="tb-group tb-colors">
      {#each COLORS as swatch (swatch)}
        <button
          type="button"
          class="tb-swatch"
          class:active={color.toLowerCase() === swatch.toLowerCase()}
          title={swatch}
          aria-label={`颜色 ${swatch}`}
          onclick={() => onColor(swatch)}
        ><i style={`background:${swatch}`}></i></button>
      {/each}
      {#if !presetColor}
        <button type="button" class="tb-swatch active" title={`当前取色 ${color}`} aria-label={`当前取色 ${color}`} onclick={() => onColor(color)}><i style={`background:${color}`}></i></button>
      {/if}
    </div>
    {#if needsLineWidth}
      <span class="tb-sep"></span>
      <div class="tb-group">
        {#each LINE_WIDTHS as width (width)}
          <button type="button" class="tb-bar-btn" class:active={lineWidth === width} title={`线宽 ${width}`} onclick={() => onLineWidth(width)}><i style={`height:${width}px`}></i></button>
        {/each}
      </div>
    {/if}
    {#if needsFontSize}
      <span class="tb-sep"></span>
      <div class="tb-group">
        {#each FONT_SIZES as size (size)}
          <button type="button" class="tb-font-btn" class:active={fontSize === size} title={`字号 ${size}`} onclick={() => onFontSize(size)}>{size}</button>
        {/each}
      </div>
    {/if}
    <span class="tb-sep"></span>
    <div class="tb-group">
      <button type="button" class="tb-action" title="撤销（⌘Z）" disabled={!canUndo} onclick={onUndo} data-od-id={anchors?.actUndo}>↶</button>
      <button type="button" class="tb-action" title="重做（⌘Y / ⌘⇧Z）" disabled={!canRedo} onclick={onRedo} data-od-id={anchors?.actRedo}>↷</button>
    </div>
  </div>

  <div class="tb-row tb-options" hidden={tool !== "arrow"}>
    <span class="tb-opt-label">箭头</span>
    {#each ARROW_STYLES as item (item.slug)}
      <button type="button" class="tb-opt" class:active={arrowStyle === item.slug} title={`箭头样式：${item.label}`} onclick={() => onArrowStyle(item.slug)}>{item.label}</button>
    {/each}
  </div>
  <div class="tb-row tb-options" hidden={tool !== "freehand" && tool !== "highlight"}>
    <span class="tb-opt-label">平滑</span>
    <button type="button" class="tb-opt" class:active={smooth} onclick={() => onSmooth(true)}>开</button>
    <button type="button" class="tb-opt" class:active={!smooth} onclick={() => onSmooth(false)}>关</button>
  </div>
  <div class="tb-row tb-options" hidden={tool !== "spotlight"}>
    <span class="tb-opt-label">羽化</span>
    {#each SPOTLIGHT_FEATHERS as value (value)}
      <button type="button" class="tb-opt" class:active={feather === value} onclick={() => onFeather(value)}>{value === 0 ? "关" : value}</button>
    {/each}
  </div>
  <div class="tb-row tb-options" hidden={tool !== "watermark"}>
    <span class="tb-opt-label">水印</span>
    <input class="tb-opt-input" value={watermarkText} placeholder="水印文字" aria-label="水印文字" spellcheck="false" onpointerdown={(event) => event.stopPropagation()} onkeydown={(event) => event.stopPropagation()} oninput={(event) => onWatermarkText(event.currentTarget.value)} />
    <span class="tb-opt-label">透明度</span>
    {#each WATERMARK_OPACITIES as value (value)}
      <button type="button" class="tb-opt" class:active={Math.abs(opacity - value) < 0.001} onclick={() => onOpacity(value)}>{Math.round(value * 100)}%</button>
    {/each}
    <div class="tb-anchors" role="group" aria-label="水印九宫格位置">
      {#each WATERMARK_ANCHORS as item (item.anchor)}
        <button type="button" class:active={anchor === item.anchor} title={item.label} aria-label={item.label} onclick={() => onAnchor(item.anchor)}></button>
      {/each}
    </div>
  </div>
  <div class="tb-row tb-options" hidden={tool !== "select"}>
    <span class="tb-opt-label">选中对象</span>
    <button type="button" class="tb-opt" disabled={!selected} title="复制选中对象（⌘D）" onclick={() => onDuplicate?.()}>复制</button>
    <button type="button" class="tb-opt" disabled={!selected} title="上移一层（⌘]）" onclick={() => onRaise?.()}>上移</button>
    <button type="button" class="tb-opt" disabled={!selected} title="下移一层（⌘[）" onclick={() => onLower?.()}>下移</button>
    <button type="button" class="tb-opt" disabled={!selected} title="删除选中对象（Delete）" onclick={() => onDelete?.()}>删除</button>
  </div>
  <div class="tb-row tb-options" hidden={tool !== "crop"}>
    <span class="tb-opt-label">裁剪</span>
    <span class="tb-opt-hint">拖动选区边框裁剪</span>
  </div>
  <div class="tb-row tb-footer">
    <span class="tb-spring"></span>
    <button type="button" class="tb-text-btn cancel" onclick={onCancel} data-od-id={anchors?.actCancel}>取消</button>
    {#if pinEdit}
      <button type="button" class="tb-text-btn copy" title="保存并写回贴图" onclick={onCommit} data-od-id={anchors?.actSave}>保存</button>
    {/if}
    {#if onCopyOnly}
      <button type="button" class="tb-text-btn copy" title="仅复制到剪贴板（⌘⇧C）" onclick={onCopyOnly} data-od-id={anchors?.actCopyonly}>仅复制</button>
    {/if}
    <button type="button" class="tb-text-btn confirm" onclick={onCommit} data-od-id={anchors?.actCommit}>完成</button>
  </div>
</div>
