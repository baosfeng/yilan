<script lang="ts">
  /** 截图标注工具条（M21 原型一比一）：模板与类名沿用 .rd-snip 原型域，样式来自原型 snip.css。 */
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
    /** dev mock 原型 parity 锚点（原型的 data-od-id，按视图映射）。 */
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
  /** M23 B7：清空全部标注需二次确认（⌘⌫ 直接清空）。 */
  let confirmingClear = $state(false);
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
    {#each tools as item (item.kind)}
      <button
        type="button"
        class="tb-tool"
        class:active={tool === item.kind}
        title={`${item.label}（${item.key.toUpperCase()}）`}
        aria-pressed={tool === item.kind}
        data-od-id={item.kind === "rectangle" ? anchors?.toolRect : item.kind === "arrow" ? anchors?.toolArrow : item.kind === "text" ? anchors?.toolText : undefined}
        onclick={() => onTool(tool === item.kind ? null : item.kind)}
      >
        <svg viewBox="0 0 24 24" aria-hidden="true">
          <path d={item.icon} />
        </svg>
        {#if hintTier === 0}
          <!-- M23 B6：tier=0 文字态 label + 键位徽标；tier=1 显示键位徽标；tier=2 仅图标（title 恒保留键位）。 -->
          <span class="lb"><kbd class="tb-key" style="height:12px;min-width:12px;margin-right:3px;padding:0 3px;border-radius:3px;font-size:9px;font-weight:600;line-height:1">{item.key.toUpperCase()}</kbd>{item.label}</span>
        {:else if hintTier === 1}
          <kbd class="tb-key" style="height:12px;min-width:12px;padding:0 3px;border-radius:3px;font-size:9px;font-weight:600;line-height:1">{item.key.toUpperCase()}</kbd>
        {/if}
      </button>
    {/each}
    <button
      type="button"
      class="tb-hint-toggle"
      title={`切换提示档：${hintText}`}
      onclick={onCycleHint}
    >Aa</button>
  </div>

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
        <!-- 取色器写入的任意色：不在预设色板里也要能看见当前默认色 -->
        <button
          type="button"
          class="tb-swatch active"
          title={`当前取色 ${color}`}
          aria-label={`当前取色 ${color}`}
          onclick={() => onColor(color)}
        ><i style={`background:${color}`}></i></button>
      {/if}
    </div>
    <span class="tb-sep"></span>
    <div class="tb-group">
      {#each LINE_WIDTHS as width (width)}
        <button
          type="button"
          class="tb-bar-btn"
          class:active={lineWidth === width}
          title={`线宽 ${width}`}
          onclick={() => onLineWidth(width)}
        ><i style={`height:${width}px`}></i></button>
      {/each}
    </div>
    <span class="tb-sep"></span>
    <div class="tb-group">
      {#each FONT_SIZES as size (size)}
        <button
          type="button"
          class="tb-font-btn"
          class:active={fontSize === size}
          title={`字号 ${size}`}
          onclick={() => onFontSize(size)}
        >{size}</button>
      {/each}
    </div>
    <span class="tb-sep"></span>
    <div class="tb-group">
      {#if onSticker}
        <button type="button" class="tb-action wide" title="添加贴纸（⌘I · PNG / JPEG，≤ 2 MB）" onclick={onSticker}><kbd class="tb-key">⌘I</kbd>贴纸</button>
      {/if}
      {#if !pinEdit}
        <button type="button" class="tb-action wide" title="滚动截图（长截图 · ⌘L）" onclick={onScroll}><kbd class="tb-key">⌘L</kbd>长截图</button>
        <button type="button" class="tb-action wide" title="识别选区文字（⌘O / 或整屏识别）" onclick={onOcr}>识别</button>
        <button type="button" class="tb-action wide" title="上传截图（⌘U · upload.json 脚本）" disabled={uploading} onclick={onUpload}>
          {#if uploading}上传中{:else}<kbd class="tb-key">⌘U</kbd>上传{/if}
        </button>
      {/if}
      <button type="button" class="tb-action" title="撤销（⌘Z）" disabled={!canUndo} onclick={onUndo} data-od-id={anchors?.actUndo}>↶</button>
      <button type="button" class="tb-action" title="重做（⌘Y / ⌘⇧Z）" disabled={!canRedo} onclick={onRedo} data-od-id={anchors?.actRedo}>↷</button>
      {#if confirmingClear}
        <button type="button" class="tb-action wide" title="确认清空全部标注" onclick={() => { confirmingClear = false; onClear(); }}>确认清空</button>
        <button type="button" class="tb-action wide" title="取消清空" onclick={() => (confirmingClear = false)}>保留</button>
      {:else}
        <button type="button" class="tb-action" title="清空标注（⌘⌫）" disabled={!canUndo && !canRedo} onclick={() => (confirmingClear = true)} data-od-id={anchors?.actClear}>⌫</button>
      {/if}
    </div>
  </div>

  <div class="tb-row tb-options" hidden={tool !== "arrow"}>
    <span class="tb-opt-label">箭头</span>
    {#each ARROW_STYLES as item (item.slug)}
      <button
        type="button"
        class="tb-opt"
        class:active={arrowStyle === item.slug}
        title={`箭头样式：${item.label}`}
        onclick={() => onArrowStyle(item.slug)}
      >{item.label}</button>
    {/each}
    <span class="tb-opt-hint">拖拽画箭头</span>
  </div>
  <div class="tb-row tb-options" hidden={tool !== "freehand" && tool !== "highlight"}>
    <span class="tb-opt-label">平滑</span>
    <button type="button" class="tb-opt" class:active={smooth} title="画笔平滑（二次曲线）" onclick={() => onSmooth(true)}>开</button>
    <button type="button" class="tb-opt" class:active={!smooth} title="画笔平滑（二次曲线）" onclick={() => onSmooth(false)}>关</button>
    <span class="tb-opt-hint">二次曲线平滑笔迹</span>
  </div>
  <div class="tb-row tb-options" hidden={tool !== "spotlight"}>
    <span class="tb-opt-label">羽化</span>
    {#each SPOTLIGHT_FEATHERS as value (value)}
      <button
        type="button"
        class="tb-opt"
        class:active={feather === value}
        title={`羽化 ${value === 0 ? "关" : `${value}pt`}`}
        onclick={() => onFeather(value)}
      >{value === 0 ? "关" : value}</button>
    {/each}
    <span class="tb-opt-hint">区域外压暗</span>
  </div>
  <div class="tb-row tb-options" hidden={tool !== "watermark"}>
    <span class="tb-opt-label">水印</span>
    <input
      class="tb-opt-input"
      value={watermarkText}
      placeholder="水印文字"
      aria-label="水印文字"
      spellcheck="false"
      onpointerdown={(event) => event.stopPropagation()}
      onkeydown={(event) => event.stopPropagation()}
      oninput={(event) => onWatermarkText(event.currentTarget.value)}
    />
    <span class="tb-opt-label">透明度</span>
    {#each WATERMARK_OPACITIES as value (value)}
      <button
        type="button"
        class="tb-opt"
        class:active={Math.abs(opacity - value) < 0.001}
        title={`透明度 ${Math.round(value * 100)}%`}
        onclick={() => onOpacity(value)}
      >{Math.round(value * 100)}%</button>
    {/each}
    <span class="tb-opt-label">位置</span>
    <div class="tb-anchors" role="group" aria-label="水印九宫格位置">
      {#each WATERMARK_ANCHORS as item (item.anchor)}
        <button
          type="button"
          class:active={anchor === item.anchor}
          title={item.label}
          aria-label={item.label}
          onclick={() => onAnchor(item.anchor)}
        ></button>
      {/each}
    </div>
  </div>
  <div class="tb-row tb-options" hidden={tool !== "select"}>
    <span class="tb-opt-label">选中</span>
    <button type="button" class="tb-opt" disabled={!selected} title="复制选中对象（⌘D）" onclick={() => onDuplicate?.()}>复制</button>
    <button type="button" class="tb-opt" disabled={!selected} title="上移一层（⌘]）" onclick={() => onRaise?.()}>上移</button>
    <button type="button" class="tb-opt" disabled={!selected} title="下移一层（⌘[）" onclick={() => onLower?.()}>下移</button>
    <button type="button" class="tb-opt" disabled={!selected} title="删除选中对象（Delete）" onclick={() => onDelete?.()}>删除</button>
    <span class="tb-opt-hint">{selected ? "拖四角缩放 · 双击改字" : "点选标注后可缩放 / 复制 / 层级"}</span>
  </div>
  <div class="tb-row tb-options" hidden={tool !== "crop"}>
    <span class="tb-opt-label">裁剪</span>
    <span class="tb-opt-hint">拖动选区边框裁剪，标注随之平移</span>
  </div>
  <div class="tb-row tb-footer">
    <span class="tb-spring"></span>
    <button type="button" class="tb-text-btn cancel" onclick={onCancel} data-od-id={anchors?.actCancel}>取消</button>
    {#if pinEdit}
      <button type="button" class="tb-text-btn copy" title="保存并写回贴图" onclick={onCommit} data-od-id={anchors?.actSave}>保存</button>
    {/if}
    {#if onCopyOnly}
      <button type="button" class="tb-text-btn copy" title="仅复制到剪贴板（⌘⇧C）；是否同时保存由「仅复制时同时保存」设置决定" onclick={onCopyOnly} data-od-id={anchors?.actCopyonly}>仅复制</button>
    {/if}
    <button type="button" class="tb-text-btn confirm" onclick={onCommit} data-od-id={anchors?.actCommit}>完成</button>
  </div>
</div>
