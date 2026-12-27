<script lang="ts">
  import { onMount, tick } from "svelte";
  import { isMockMode } from "../mock";
  import { demoScene, installSnipDevMock, mockDesktopImage } from "./devmock";
  import { DEMO_ANCHORS, type AnchorMap } from "./anchors";
  import HistoryGallery from "./HistoryGallery.svelte";
  import PinManager from "./PinManager.svelte";
  import PinShowcase from "./PinShowcase.svelte";
  import SnipSpec from "./SnipSpec.svelte";
  import {
    cancelSnip,
    cancelPinEdit,
    cancelHistoryEdit,
    captureRegions,
    commitPinEdit,
    commitHistoryEdit,
    commitSnip,
    copyOverlayText,
    copySnipPath,
    fetchBackdrop,
    fetchControlAt,
    fetchHistoryBackdrop,
    fetchPinEditBackdrop,
    fetchSnipPermission,
    ocrRegion,
    openSnipFile,
    openSnipWith,
    pickSaveDirectory,
    pinFromSelection,
    revealSnipPath,
    scrollCapture,
    scrollStop,
    scrollFinish,
    uploadSelection,
  } from "./api";
  import { beginSnip } from "./api";
  import { flattenSelection, isDegenerate, normRect, preloadSticker, setStickerRedraw } from "./annotations";
  import {
    annotationBounds,
    clampMoveDelta,
    deleteAnnotation,
    duplicateAnnotation,
    hitAnnotation,
    hitAnnotationHandle,
    lowerAnnotation,
    raiseAnnotation,
    resizedAnnotation,
    translateAnnotation,
    updateAnnotationStyle,
  } from "./editing";
  import { fitStickerRect, stickerFileError, stickerSizeError } from "./sticker";
  import { runAutotest as runAutotestDrive } from "./autotest";
  import { record, redo as redoHistory, takeSnapshot, undo as undoHistory, type Snapshot } from "./history";
  import { resolveKey } from "./keys";
  import { nudgeAnnotation, nudgeSelection } from "./nudge";
  import { clampRect, dragRect, hitHandle, nextNumber, resizeRect, translateRect } from "./geometry";
  import { formatSize } from "./geometry";
  import { formatHex } from "./magnifier";
  import { sampleBackdropColor } from "./sampling";
  import {
    DEFAULT_WATERMARK,
    TOOLS,
    nextHintTier,
    readHintTier,
    readKeyHintsVisible,
    toolKeyLabel,
    toolLabel,
    writeHintTier,
    writeKeyHintsVisible,
  } from "./tools";
  import { settingsGet } from "../settings/api";
  import {
    DEFAULT_SNIP_UI_PREFS,
    prefsFromSnip,
    resolveToolbarTools,
    wheelAdjustedStyle,
    type SnipUiPrefs,
  } from "./prefs";
  import { cycleWindow, selectionForWindow } from "./windows";
  import {
    controlAtPoint,
    controlLabel,
    escapeAction,
    resolveTarget,
    toggleLayer as nextTargetLayer,
    toggleMultiSelection,
  } from "./targets";
  import { renderScene } from "./render";
  import type {
    Annotation,
    ArrowStyle,
    ControlView,
    Handle,
    Point,
    Rect,
    TargetLayer,
    ToolKind,
    WatermarkAnchor,
    WindowView,
  } from "./types";
  import Magnifier from "./Magnifier.svelte";
  import OcrPanel from "./OcrPanel.svelte";
  import Toolbar from "./Toolbar.svelte";
  import {
    blockRect,
    categoryLabel,
    ocrFlowInitial,
    ocrFlowReduce,
    privacyMosaicAnnotations,
    requestOptions,
    type OcrFlowState,
    type OcrUiOptions,
  } from "./ocr";
  import {
    quickActionEntries,
    quickActionForDigit,
    quickActionTarget,
    type QuickActionKind,
  } from "./quickActions";
  import "./overlay.css";
  import "../../../../.open-design/redesign/src/domains/snip.css";

  interface Props {
    sessionId: string;
    displayId: number;
    /** 抓屏像素 ÷ 屏幕点：尺寸标签与压平导出都用它。 */
    scale: number;
  }

  let { sessionId, displayId, scale: initialScale }: Props = $props();
  /** 抓屏像素 ÷ 屏幕点；贴图再标注窗会在底图加载后改成贴图自己的比例。 */
  // svelte-ignore state_referenced_locally
  let scale = $state(initialScale);

  const params = new URLSearchParams(location.search);
  const autotest = params.get("autotest");
  /** Vite dev（非 Tauri）直达：?overlay=demo&display=0&scale=1&demo=<view>。 */
  const demoView = isMockMode ? params.get("demo") : null;
  /** 独立屏幕浮层窗口入口：?overlay=history-gallery | pin-manager（Rust snip_sheet_open 创建）。 */
  const sheetKind = $derived(sessionId === "history-gallery" ? "history" : sessionId === "pin-manager" ? "pin" : null);
  /** dev mock 直达视图的原型锚点映射（生产 demoView=null → A=null，不输出 data-od-id）。 */
  const A = $derived<AnchorMap | null>(demoView ? (DEMO_ANCHORS[demoView] ?? null) : null);
  installSnipDevMock();
  // M11.6：URL `mode=scroll|ocr` 来自 scroll / ocr 全局热键；框选后自动开始对应流程。
  const entryMode = params.get("mode") ?? "region";
  // M11.6：URL `pinEdit=<id>` 表示这是贴图内再标注窗（复用同一套覆盖层标注 / 压平）。
  const pinEditRaw = params.get("pinEdit");
  const pinEditId =
    pinEditRaw !== null && Number.isFinite(Number(pinEditRaw)) ? Number(pinEditRaw) : null;
  const pinEdit = pinEditId !== null;
  // M11.5：URL `historyEdit=<id>` 是历史重开标注窗（底图 = 历史原图 + sidecar 标注）。
  const historyEditRaw = params.get("historyEdit");
  const historyEdit = historyEditRaw !== null && historyEditRaw.length > 0;
  const countdownMs = Number(params.get("countdown"));
  const countdownTotal = Number.isFinite(countdownMs) && countdownMs > 0 ? countdownMs : 0;
  const isCountdown = countdownTotal > 0;

  let viewport = $state({ w: window.innerWidth, h: window.innerHeight });
  let canvasEl: HTMLCanvasElement | undefined = $state();
  let backdrop = $state<HTMLImageElement | null>(null);
  let backdropUrl = $state<string | null>(null);
  /** 底图解码完成计数：放大镜据此重绘（img.onload 不会让当前状态重新触发 effect）。 */
  let backdropRevision = $state(0);
  let loadError = $state<string | null>(null);
  let busy = $state(false);
  let lastUndo = $state("");
  let countdownLeft = $state(countdownTotal);
  const countdownDigit = $derived(Math.max(1, Math.ceil(countdownLeft / 1000)));

  let windows = $state<WindowView[]>([]);
  let selection = $state<Rect | null>(null);
  let annotations = $state<Annotation[]>([]);
  /** M16.3：选择工具选中的标注 id（仅覆盖层 UI 状态，不进 sidecar / 撤销快照）。 */
  let selectedId = $state<number | null>(null);
  /** 撤销快照：标注 + 选区（裁剪改的是选区，必须一起回滚）；纯逻辑在 history.ts。 */
  let undoStack = $state<Snapshot[]>([]);
  let redoStack = $state<Snapshot[]>([]);
  /** 滚动截图卡片与状态（running 期间覆盖层内容必须清空）。 */
  type ScrollStatus = "success" | "partial" | "failed";
  interface ScrollCard {
    phase: "running" | "done";
    /** 三态（完成态显示三色状态条）。 */
    status: ScrollStatus | "";
    /** 本次滚动模式 auto / manual / up。 */
    mode: "auto" | "manual" | "up";
    segments: number;
    heightPt: number;
    pixelW: number;
    pixelH: number;
    /** 拼接后的像素高度（三态状态条「已拼 N px」）。 */
    stitchedHeight: number | null;
    path: string;
    reason: string;
    message: string;
  }
  let scroll = $state<ScrollCard | null>(null);
  function scrollStatusLabel(status: ScrollStatus | ""): string {
    return status === "success" ? "长截图完成" : status === "partial" ? "长截图部分完成" : "长截图失败";
  }
  function scrollModeLabel(mode: ScrollCard["mode"]): string {
    return mode === "manual" ? "手动" : mode === "up" ? "向上" : "自动";
  }
  let tool = $state<ToolKind | null>(null);
  let color = $state(DEFAULT_SNIP_UI_PREFS.annotation.color);
  let lineWidth = $state(DEFAULT_SNIP_UI_PREFS.annotation.lineWidth);
  /** M16.3 / P1-4c：箭头样式与新画笔的平滑开关（仅本会话，不新增设置键）。 */
  let arrowStyle = $state<ArrowStyle>("standard");
  let smooth = $state(false);
  let fontSize = $state(DEFAULT_SNIP_UI_PREFS.annotation.fontSize);
  let dashed = $state(DEFAULT_SNIP_UI_PREFS.annotation.dashed);
  let bold = $state(DEFAULT_SNIP_UI_PREFS.annotation.bold);
  let blurRadius = $state(DEFAULT_SNIP_UI_PREFS.annotation.blurRadius);
  /** 聚光灯羽化（点）。 */
  let feather = $state(24);
  /** 水印透明度与文字、九宫格位置。 */
  let opacity = $state(0.3);
  let watermarkText = $state(DEFAULT_WATERMARK);
  let anchor = $state<WatermarkAnchor>("bottomRight");
  let hintTier = $state(0);
  /** 键位提示层：按需显示（默认隐藏，F1 切换并本地持久化）。 */
  let showKeyHints = $state(false);
  /** 覆盖层消费的截图设置（字族 / 马赛克块 / 滚轮调值 / OCR 后贴图 / 工具栏动作）。 */
  let snipPrefs = $state<SnipUiPrefs>(DEFAULT_SNIP_UI_PREFS);
  let textEdit = $state<{ x: number; y: number; value: string; rect?: Rect; targetId?: number } | null>(null);
  let textInputEl: HTMLInputElement | undefined = $state();
  let stickerInputEl: HTMLInputElement | undefined = $state();
  let cursor = $state<Point | null>(null);
  let shiftHeld = $state(false);
  let hoverWindow = $state<WindowView | null>(null);
  let hoverRect = $state<Rect | null>(null);
  /** M16.4：当前命中层（窗口 / 控件，Tab 切换；默认窗口保持旧行为）。 */
  let targetLayer = $state<TargetLayer>("window");
  let hoverKind = $state<"window" | "control">("window");
  /** 当前悬停展示的控件（仅控件层命中时非 null）。 */
  let hoverControlShown = $state<ControlView | null>(null);
  /** 最近一次 AX 探测缓存（节流；指针离开控件框即视为失效）。 */
  let hoverControl = $state<ControlView | null>(null);
  let axPermission = $state<boolean | null>(null);
  /** 多选态（≥2 个区域；单区域回普通 selection）。 */
  let multiRegions = $state<Rect[]>([]);
  let multiPending = false;
  let windowIndex = $state<number | null>(null);
  let pickToast = $state<string | null>(null);
  /** 取色提示专用色值（原型 11 quick 的 .pick-toast：已复制 <code>#…</code> 到剪贴板）。 */
  let pickColorHex = $state<string | null>(null);
  let copyPath = $state("");
  let clickCandidate: Rect | null = null;
  /** OCR 结果面板状态（非 null 时面板打开，画布选区锁定）。 */
  let ocr = $state<OcrFlowState>(ocrFlowInitial());
  let ocrApplied = $state(false);
  let uploading = $state(false);
  /** 输出增强预设（M11.5）：空串 = 跟随设置默认。 */
  let outputPreset = $state("");
  /** M16.4：提交后动作设置（是否停留显示快速动作条 / 配置的 App）。 */
  // M23 B9：showQuickActions 默认 true（显式 false 才关闭）。
  let afterCapture = $state({ showQuickActions: true, openWith: "" });
  interface QuickActionsState {
    path: string;
    openWith: string;
    notice: string;
    error: string;
  }
  /** 提交成功且后端保留覆盖层时的快速动作条；null = 未显示。 */
  let quickActions = $state<QuickActionsState | null>(null);
  let quickActionBusy = $state<QuickActionKind | null>(null);
  let quickCardEl: HTMLDivElement | undefined = $state();
  let quickFocused: string | null = $state(null);
  let quickPrevFocus: HTMLElement | null = null;
  /** B8：OCR 面板打开前的焦点位置，关闭只关面板并还焦点。 */
  let ocrPrevFocus: HTMLElement | null = null;
  let toastTimer: number | undefined;

  type DragMode = "create" | "move" | "resize" | "draw" | "moveAnnotation" | "resizeAnnotation";
  interface DragState {
    mode: DragMode;
    anchor: Point;
    handle?: Handle;
    origin?: Rect;
    annotation?: Annotation;
    /** 拖动前的选中标注副本（移动时按位移整体平移）。 */
    originAnnotation?: Annotation;
    historyPushed?: boolean;
  }
  let drag: DragState | null = null;
  let serial = 1;
  let frame = 0;

  const canUndo = $derived(undoStack.length > 0);
  const canRedo = $derived(redoStack.length > 0);
  const selectedAnnotation = $derived(annotations.find((item) => item.id === selectedId) ?? null);
  const showMagnifier = $derived(
    !isCountdown && !!backdrop && !!cursor && !busy && !textEdit && !ocr.open && !quickActions && !hoverWindow && (tool === "pick" || !selection),
  );
  const hoverLabel = $derived(
    hoverControlShown
      ? controlLabel(hoverControlShown)
      : hoverWindow
        ? hoverWindow.owner || hoverWindow.title || (hoverWindow.dock ? "Dock" : "窗口")
        : "",
  );
  const layerStatus = $derived.by(() => {
    if (targetLayer === "window") return "窗口层";
    if (axPermission === false) return "控件层 · 无辅助功能权限（回退窗口）";
    if (cursor && !hoverControlShown) return "控件层 · 此处无控件（回退窗口）";
    return "控件层";
  });
  /** 隐私候选框：识别完成、未应用马赛克前按候选块框标出（琥珀虚线）。 */
  const candidateMarks = $derived.by(() => {
    const state = ocr;
    if (!state.open || state.reselect || state.phase !== "done" || !state.result || !state.selection || ocrApplied) {
      return [];
    }
    return state.result.candidates.map((candidate) => ({
      rect: blockRect(candidate, state.selection as Rect, scale),
      label: categoryLabel(candidate.category),
    }));
  });

  /** 原型 .snip-hint：主提示 + 右侧状态（选择 / 标注 / OCR / 滚动 / 多选）。 */
  const hintMain = $derived.by(() => {
    if (loadError) return `背景图加载失败：${loadError}`;
    if (!backdrop && !isCountdown) return "正在准备截图…";
    if (scroll) return "滚动长截图 · 选区内向下滚动";
    if (multiRegions.length > 0) return "多选拼合 · Shift+点击多区域";
    if (ocr.open) return `OCR 结果 · 选区 ${selection ? formatSize(selection, scale) : "—"}`;
    if (textEdit) return "文字输入态 · 输入后 Enter 提交 · Esc 取消";
    if (selection && tool) {
      // dev mock 对表：原型 overlay-hints / overlay-options 的主提示文案随视图演示（生产 demoView=null）。
      if (demoView === "hints") return "标注态 · F1 键位提示层（默认显示）";
      if (demoView === "options") return "标注态 · 工具选项随激活工具切换";
      return "标注态 · 点选工具后在选区里绘制";
    }
    if (selection) return "选区已锁定 · 选工具开始标注 · Enter 完成";
    return "拖拽框选 · 单击选窗口 · Tab 切层 · Shift+点击多选";
  });
  const hintDim = $derived.by(() => {
    if (scroll) {
      return scroll.phase === "running"
        ? "进行中"
        : `${scrollModeLabel(scroll.mode)} · ${scrollStatusLabel(scroll.status)}`;
    }
    if (multiRegions.length > 0) return `已选 ${multiRegions.length} 个区域`;
    if (ocr.open) return ocr.result ? `本地 Vision · ${ocr.result.text.length} 字` : "本地 Vision";
    if (textEdit) return `文字 · ${fontSize}px`;
    if (selection && tool) return `标注 · ${toolLabel(tool)}`;
    return `${layerStatus} · ${entryMode === "scroll" ? "滚动截图" : entryMode === "ocr" ? "OCR 识别" : "区域截图"}`;
  });
  /** M24 D8：原型 .snip-hint 的补充键位片段（随态变化；滚动中显示 Enter/Esc）。 */
  const hintExtras = $derived.by(() => {
    const saveKeys = "⌘L 长截图 · ⌘I 贴纸 · ⌘U 上传 · ⌘⇧S 另存为";
    if (scroll) {
      return scroll.phase === "running"
        ? ["Enter 手动完成 · Esc 取消", "方向键微调选区 1px · Shift+方向 10px", saveKeys]
        : ["方向键微调选区 1px · Shift+方向 10px", saveKeys];
    }
    if (pinEdit || historyEdit || multiRegions.length > 0 || ocr.open || textEdit || isCountdown) return [];
    if (loadError || (!backdrop && !isCountdown)) return [];
    if (selection && tool) {
      if (demoView === "hints") return ["方向键微调标注 1px · Shift+方向 10px"];
      return ["方向键微调标注 1px · Shift+方向 10px", saveKeys, "F1 键位提示"];
    }
    if (!selection && hoverWindow) return [];
    return ["方向键微调选区 1px · Shift+方向 10px", saveKeys, "F1 键位提示"];
  });
  /** 选区外暗幕由画布绘制；快速动作 / 多选（SVG 孔洞）/ 取色提示态不画。 */
  const dimScene = $derived(!quickActions && multiRegions.length === 0);
  /** 多选态孔洞暗幕 path（evenodd：外框 + 各区域）。 */
  const multiPath = $derived.by(() => {
    const outer = `M0 0H${viewport.w}V${viewport.h}H0Z`;
    const holes = multiRegions
      .map((rect) => `M${rect.x} ${rect.y}H${rect.x + rect.w}V${rect.y + rect.h}H${rect.x}Z`)
      .join(" ");
    return holes ? `${outer} ${holes}` : outer;
  });
  const multiMode = $derived(multiRegions.length > 0 && !selection && !scroll && !ocr.open && !quickActions);
  const showHover = $derived(!!hoverRect && !selection && !scroll && !ocr.open && !quickActions && multiRegions.length === 0);
  const hoverTagBelow = $derived(!!hoverRect && hoverRect.y < 40);

  const toolbarStyle = $derived.by(() => {
    const selected = selection;
    const placement = snipPrefs.toolbar.position;
    // 14 个工具 + 选项行后工具条更宽更高：按行数估高，避免贴边被裁或钻到 Dock 下。
    const optionRows =
      tool === "watermark"
        ? 3
        : tool === "spotlight" || tool === "crop" || tool === "arrow" || tool === "freehand" || tool === "highlight" || tool === "select"
          ? 1
          : 0;
    const height = 96 + optionRows * 26;
    if (!selected) {
      if (!snipPrefs.toolbar.pinned) return "display:none";
      // snip.toolbar.pinned：无选区也常驻；按 position 放屏内边缘。
      if (placement === "left") return `left:12px;top:${Math.max(8, viewport.h / 2 - height / 2)}px;`;
      if (placement === "right") return `right:12px;top:${Math.max(8, viewport.h / 2 - height / 2)}px;`;
      return `left:${viewport.w / 2}px;top:32px;transform:translate(-50%, 0);`;
    }
    if (placement === "bottom") {
      // 原型 / 联调 mock 保持底部居中对照；生产默认改为「鼠标停下后出现在鼠标处」。
      if (isMockMode) return !selected && !snipPrefs.toolbar.pinned ? "display:none" : "";
      const anchor = toolbarAnchor;
      if (!anchor) return "display:none";
      const half = 420;
      const minLeft = Math.min(half, viewport.w / 2);
      const maxLeft = Math.max(viewport.w - half, viewport.w / 2);
      const left = Math.min(Math.max(anchor.x, minLeft), maxLeft);
      const below = anchor.y + 18;
      const canBelow = below + height <= viewport.h - 8;
      const top = canBelow ? below : Math.max(8, anchor.y - 14 - height);
      return `left:${left}px;top:${top}px;transform:translate(-50%, 0);`;
    }
    if (placement === "left" || placement === "right") {
      const top = Math.min(Math.max(selected.y + selected.h / 2 - height / 2, 8), Math.max(8, viewport.h - height - 8));
      return placement === "left" ? `left:12px;top:${top}px;` : `right:12px;top:${top}px;`;
    }
    const half = 300;
    const left = Math.min(Math.max(selected.x + selected.w / 2, half), viewport.w - half);
    const below = selected.y + selected.h + 10;
    const canBelow = below + height <= viewport.h - 8;
    const canAbove = selected.y - 10 - height >= 8;
    // position=top 优先选区上方；放不下再换边，两边都放不下放屏内顶部居中。
    if (!canAbove && !canBelow) {
      return `left:${viewport.w / 2}px;top:32px;transform:translate(-50%, 0);`;
    }
    const above = canAbove;
    const top = above ? selected.y - 10 : below;
    return `left:${left}px;top:${top}px;transform:translate(-50%, ${above ? "-100%" : "0"});`;
  });

  /** 默认工具条（bottom）：等鼠标停下 180ms 后出现在鼠标处并停留，直到下一次拖选。 */
  let toolbarAnchor = $state<Point | null>(null);
  let toolbarIdleTimer: number | undefined;
  $effect(() => {
    const selected = selection;
    const point = cursor;
    if (!selected) {
      toolbarAnchor = null;
      return;
    }
    if (isMockMode || toolbarAnchor !== null || !point) return;
    if (toolbarIdleTimer !== undefined) window.clearTimeout(toolbarIdleTimer);
    toolbarIdleTimer = window.setTimeout(() => {
      toolbarIdleTimer = undefined;
      toolbarAnchor = cursor;
    }, 180);
  });

  async function loadSnipPrefs() {
    try {
      const settings = await settingsGet();
      snipPrefs = prefsFromSnip(settings.snip);
      const after = settings.snip.afterCapture;
      afterCapture = {
        showQuickActions: after?.showQuickActions !== false,
        openWith: typeof after?.openWith === "string" ? after.openWith : "",
      };
      // 初始标注样式取设置（新开覆盖层生效）；工具栏提示档 / 位置 / 常驻由 snipPrefs.toolbar 驱动。
      const annotation = snipPrefs.annotation;
      color = annotation.color;
      lineWidth = annotation.lineWidth;
      fontSize = annotation.fontSize;
      dashed = annotation.dashed;
      bold = annotation.bold;
      blurRadius = annotation.blurRadius;
      hintTier = snipPrefs.toolbar.showHints ? readHintTier() : 2;
    } catch (error) {
      console.warn("读取截图设置失败（沿用默认）", error);
    }
  }

  /** `snip.scrollAdjustEnabled`：当前工具下滚轮调线宽（形状类）/ 字号（文字、序号）。 */
  function onWheel(event: WheelEvent) {
    if (!snipPrefs.scrollAdjustEnabled) return;
    if (busy || scroll || ocr.open || textEdit || isCountdown || quickActions) return;
    if (event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) return;
    const next = wheelAdjustedStyle(tool, { lineWidth, fontSize }, event.deltaY);
    if (!next) return;
    event.preventDefault();
    const fontChanged = next.fontSize !== fontSize;
    lineWidth = next.lineWidth;
    fontSize = next.fontSize;
    notify(fontChanged ? `字号 ${next.fontSize}` : `线宽 ${next.lineWidth}`, 2000);
  }

  onMount(() => {
    if (sheetKind) return;
    hintTier = readHintTier();
    showKeyHints = isMockMode ? true : readKeyHintsVisible();
    updateViewport();
    if (isCountdown) {
      void loadSnipPrefs();
      // demo=delay 冻结在起始数字，便于截图对照原型 10-overlay-delay。
      if (!demoView) startCountdown();
    } else if (pinEditId !== null) {
      void Promise.all([loadSnipPrefs(), loadPinEditBackdrop(pinEditId)]).then(() => applyDemoIfAny());
    } else if (historyEdit) {
      void Promise.all([loadSnipPrefs(), loadHistoryEditBackdrop()]).then(() => applyDemoIfAny());
    } else {
      void Promise.all([loadSnipPrefs(), loadBackdrop()]).then(() => applyDemoIfAny());
      void loadPermission();
      if (autotest) void runAutotest();
    }
    const focus = () => canvasEl?.focus();
    focus();
    const onKeyUp = (event: KeyboardEvent) => {
      if (event.key === "Shift") shiftHeld = false;
    };
    window.addEventListener("focus", focus);
    window.addEventListener("keyup", onKeyUp);
    window.addEventListener("wheel", onWheel, { passive: false });
    setStickerRedraw(scheduleDraw);
    return () => {
      window.removeEventListener("focus", focus);
      window.removeEventListener("keyup", onKeyUp);
      window.removeEventListener("wheel", onWheel);
      setStickerRedraw(null);
      if (countdownTimer) window.clearInterval(countdownTimer);
      if (toastTimer) window.clearTimeout(toastTimer);
      if (probeTimer) window.clearTimeout(probeTimer);
    };
  });

  let countdownTimer: number | undefined;

  function startCountdown() {
    countdownLeft = countdownTotal;
    countdownTimer = window.setInterval(() => {
      countdownLeft = Math.max(0, countdownLeft - 100);
      if (countdownLeft <= 0) {
        if (countdownTimer) window.clearInterval(countdownTimer);
        countdownTimer = undefined;
      }
    }, 100);
  }

  $effect(() => {
    void selection;
    void annotations;
    void viewport;
    void backdrop;
    void hoverRect;
    void hoverWindow;
    void hoverKind;
    void hoverControlShown;
    void hoverLabel;
    void targetLayer;
    void multiRegions;
    void scroll;
    void ocr;
    void ocrApplied;
    void candidateMarks;
    scheduleDraw();
  });

  /** dev mock 直达：底图加载后按 demo=<view> 预置场景状态（生产 demoView=null 不执行）。 */
  function applyDemoIfAny() {
    if (!demoView) return;
    const scene = demoScene(demoView);
    if (!scene) return;
    if (scene.selection !== undefined) selection = scene.selection;
    if (scene.annotations) annotations = scene.annotations.map((item) => ({ ...item }));
    if (scene.tool !== undefined) tool = scene.tool;
    if (scene.textEdit !== undefined) textEdit = scene.textEdit;
    if (scene.ocr) ocr = scene.ocr;
    if (scene.scroll) scroll = scene.scroll;
    if (scene.multiRegions) multiRegions = scene.multiRegions;
    if (scene.quickActions) void openQuickActions(scene.quickActions);
    if (scene.cursor) cursor = scene.cursor;
    if (scene.pickColorHex) {
      pickColorHex = scene.pickColorHex;
      pickToast = "color";
    }
    if (scene.hoverWindow) {
      hoverWindow = scene.hoverWindow;
      hoverRect = scene.hoverRect ?? null;
      hoverKind = "window";
      hoverControlShown = null;
    }
    if (scene.fontSize) fontSize = scene.fontSize;
    if (scene.color) color = scene.color;
    scheduleDraw();
  }

  async function loadBackdrop() {
    try {
      const payload = await fetchBackdrop(sessionId, displayId);
      windowIndex = null;
      windows = payload.windows;
      backdropUrl = payload.image;
    } catch (error) {
      loadError = String(error);
      console.error("覆盖层背景图加载失败", error);
    }
  }

  /** 贴图内再标注：底图 = 贴图当前位图；选区固定为整个窗口（不裁剪，只叠加标注）。 */
  async function loadPinEditBackdrop(id: number) {
    try {
      const payload = await fetchPinEditBackdrop(id);
      backdropUrl = payload.image;
      scale = payload.scale;
      selection = { x: 0, y: 0, w: window.innerWidth, h: window.innerHeight };
      tool = null;
      selectedId = null;
    } catch (error) {
      loadError = String(error);
      console.error("贴图底图加载失败", error);
    }
  }

  /** 历史重开：底图 = 保存的原图；标注 / 选区来自 sidecar（后端已平移到原图坐标）。 */
  async function loadHistoryEditBackdrop() {
    try {
      const payload = await fetchHistoryBackdrop(sessionId);
      backdropUrl = payload.image;
      scale = payload.scale;
      selection = payload.selection;
      annotations = (payload.annotations as unknown as Annotation[]).map((item) => ({
        ...item,
        points: item.points ?? [],
      }));
      serial = annotations.reduce((max, item) => Math.max(max, item.id ?? 0), 0) + 1;
      tool = null;
      selectedId = null;
    } catch (error) {
      loadError = String(error);
      console.error("历史底图加载失败", error);
    }
  }

  async function loadPermission() {
    try {
      const status = await fetchSnipPermission();
      axPermission = status.accessibility === true;
    } catch (error) {
      console.warn("读取截图权限失败（控件层按无权限处理）", error);
      axPermission = false;
    }
  }

  function updateViewport() {
    viewport = { w: window.innerWidth, h: window.innerHeight };
  }

  function scheduleDraw() {
    if (frame) return;
    frame = requestAnimationFrame(() => {
      frame = 0;
      draw();
    });
    // 兜底：覆盖层在后台 / 非激活时 rAF 可能不触发，首帧会停在透明状态。
    window.setTimeout(() => {
      if (!frame) return;
      cancelAnimationFrame(frame);
      frame = 0;
      draw();
    }, 120);
  }

  function draw() {
    const canvas = canvasEl;
    if (!canvas) return;
    const dpr = window.devicePixelRatio || 1;
    const pixelWidth = Math.round(viewport.w * dpr);
    const pixelHeight = Math.round(viewport.h * dpr);
    if (canvas.width !== pixelWidth || canvas.height !== pixelHeight) {
      canvas.width = pixelWidth;
      canvas.height = pixelHeight;
    }
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    if (scroll?.phase === "running") {
      // 抓取期间覆盖层必须完全透明：窗口保留（Esc 仍可响应），像素上什么都不画。
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      ctx.clearRect(0, 0, viewport.w, viewport.h);
      return;
    }
    renderScene(ctx, {
      dpr,
      width: viewport.w,
      height: viewport.h,
      selection,
      annotations,
      draft: drag?.annotation ?? null,
      backdrop,
      scale,
      dim: dimScene,
      hover: hoverRect,
      hoverLabel,
      hoverKind,
      multi: multiRegions.map((rect) => ({ rect, kind: "window" as const })),
      marks: candidateMarks,
      selected: selectedAnnotation,
    });
  }

  function pointOf(event: { clientX: number; clientY: number }): Point {
    const bounds = canvasEl?.getBoundingClientRect();
    const left = bounds?.left ?? 0;
    const top = bounds?.top ?? 0;
    return { x: event.clientX - left, y: event.clientY - top };
  }

  function clearHover() {
    hoverWindow = null;
    hoverRect = null;
    hoverKind = "window";
    hoverControlShown = null;
  }

  // M16.4：AX 控件探测（节流 ≥100ms、同时最多一个在途请求、后台线程执行）。
  const CONTROL_PROBE_INTERVAL_MS = 100;
  let probeTimer: number | undefined;
  let probeInFlight = false;
  let pendingProbePoint: Point | null = null;
  let lastProbeAt = -CONTROL_PROBE_INTERVAL_MS;
  let probeSeq = 0;

  function cachedControl(point: Point): ControlView | null {
    return controlAtPoint(hoverControl, point);
  }

  function targetAt(point: Point) {
    return resolveTarget(windows, cachedControl(point), point, viewport, targetLayer);
  }

  function scheduleControlProbe(point: Point) {
    if (axPermission === false || isCountdown || pinEdit || historyEdit) return;
    if (ocr.open && !ocr.reselect) return;
    pendingProbePoint = point;
    if (probeTimer !== undefined || probeInFlight) return;
    const wait = Math.max(0, CONTROL_PROBE_INTERVAL_MS - (performance.now() - lastProbeAt));
    probeTimer = window.setTimeout(() => {
      probeTimer = undefined;
      void flushControlProbe();
    }, wait);
  }

  async function flushControlProbe() {
    if (probeInFlight) return;
    const point = pendingProbePoint;
    pendingProbePoint = null;
    if (!point || axPermission === false) return;
    probeInFlight = true;
    lastProbeAt = performance.now();
    const seq = ++probeSeq;
    try {
      const control = await fetchControlAt({ sessionId, displayId, point });
      if (seq !== probeSeq) return;
      hoverControl = control;
      if (targetLayer === "control" && cursor && !selection) updateHover(cursor);
    } catch (error) {
      console.warn("控件探测失败（回退窗口层）", error);
      if (seq === probeSeq) hoverControl = null;
    } finally {
      probeInFlight = false;
      if (pendingProbePoint && probeTimer === undefined) {
        const wait = Math.max(0, CONTROL_PROBE_INTERVAL_MS - (performance.now() - lastProbeAt));
        probeTimer = window.setTimeout(() => {
          probeTimer = undefined;
          void flushControlProbe();
        }, wait);
      }
    }
  }

  /** 无选区时悬停：窗口层高亮窗口；控件层优先控件（绿色细线 + role/标题），否则回退窗口。 */
  function updateHover(point: Point) {
    if (selection) {
      clearHover();
      return;
    }
    const hit = targetAt(point);
    if (!hit) {
      clearHover();
      return;
    }
    hoverWindow = hit.window;
    hoverRect = hit.rect;
    hoverKind = hit.layer;
    hoverControlShown = hit.layer === "control" ? hit.control : null;
  }

  function onPointerDown(event: PointerEvent) {
    if (event.button !== 0 || busy || isCountdown || (ocr.open && !ocr.reselect) || quickActions) return;
    const point = pointOf(event);
    toolbarAnchor = null;
    // M16.4：Shift+click 多选（控件层用缓存控件，必要时异步补一次探测）。
    if (event.shiftKey && !pinEdit && !historyEdit) {
      event.preventDefault();
      void shiftSelectAt(point);
      return;
    }
    if (multiRegions.length > 0) multiRegions = [];
    if (ocr.open && ocr.reselect) {
      // 连续识别 / 重新选择：画布解锁，忽略当前工具；拖拽或单击窗口选新区域。
      const hit = targetAt(point);
      clickCandidate = hit?.rect ?? null;
      hoverWindow = hit?.window ?? null;
      hoverRect = hit?.rect ?? null;
      hoverKind = hit?.layer ?? "window";
      hoverControlShown = hit?.layer === "control" ? hit.control : null;
      selection = null;
      drag = { mode: "create", anchor: point };
      return;
    }
    if (tool === "pick") {
      void pickColor(point);
      return;
    }
    if (tool === "select") {
      const area = selection;
      if (!area) return;
      const current = annotations.find((item) => item.id === selectedId) ?? null;
      const dragHandle = current ? hitAnnotationHandle(current, point, area) : null;
      if (current && dragHandle) {
        drag = { mode: "resizeAnnotation", anchor: point, handle: dragHandle, originAnnotation: current };
        return;
      }
      const hit = hitAnnotation(annotations, point, area);
      if (hit) {
        selectedId = hit.id;
        drag = { mode: "moveAnnotation", anchor: point, originAnnotation: hit };
      } else {
        selectedId = null;
      }
      scheduleDraw();
      return;
    }
    const selected = selection;
    if (pinEdit) {
      // 贴图再标注：选区固定全窗；不移动 / 不裁剪 / 不新建选区，只叠加标注。
      if (!selected || tool === null || tool === "crop") return;
      const inside =
        point.x >= selected.x &&
        point.x <= selected.x + selected.w &&
        point.y >= selected.y &&
        point.y <= selected.y + selected.h;
      if (!inside) return;
      if (tool === "text") {
        void openText(point);
      } else if (tool === "number") {
        addNumber(point);
      } else if (tool === "watermark") {
        addWatermark(point);
      } else {
        drag = { mode: "draw", anchor: point, annotation: makeAnnotation(tool, point) };
      }
      return;
    }
    if (selected) {
      const handle = hitHandle(selected, point, 8);
      if (handle) {
        // 裁剪模式下手柄就是「改输出选区」，要进撤销栈。
        if (tool === "crop") pushHistory();
        drag = { mode: "resize", anchor: point, handle, origin: { ...selected } };
        return;
      }
      const inside =
        point.x >= selected.x &&
        point.x <= selected.x + selected.w &&
        point.y >= selected.y &&
        point.y <= selected.y + selected.h;
      if (inside) {
        if (tool === null || tool === "crop") {
          if (tool === "crop") pushHistory();
          drag = { mode: "move", anchor: point, origin: { ...selected } };
        } else if (tool === "text") {
          void openText(point);
        } else if (tool === "number") {
          addNumber(point);
        } else if (tool === "watermark") {
          addWatermark(point);
        } else {
          drag = { mode: "draw", anchor: point, annotation: makeAnnotation(tool, point) };
        }
        return;
      }
    }
    // 无选区：先记下点中的窗口；位移 < 4pt 视为单击选中，否则按自由框选。
    const hit = targetAt(point);
    clickCandidate = hit?.rect ?? null;
    hoverWindow = hit?.window ?? null;
    hoverRect = hit?.rect ?? null;
    hoverKind = hit?.layer ?? "window";
    hoverControlShown = hit?.layer === "control" ? hit.control : null;
    selection = null;
    drag = { mode: "create", anchor: point };
  }

  function onPointerMove(event: PointerEvent) {
    if (isCountdown || (ocr.open && !ocr.reselect)) return;
    const point = pointOf(event);
    cursor = point;
    shiftHeld = event.shiftKey;
    if (!drag) {
      if (!busy) {
        updateHover(point);
        if (!selection) scheduleControlProbe(point);
      }
      scheduleDraw();
      return;
    }
    if (busy) return;
    if (drag.mode === "create") {
      selection = dragRect(drag.anchor, point);
    } else if (drag.mode === "move" && drag.origin) {
      const dx = point.x - drag.anchor.x;
      const dy = point.y - drag.anchor.y;
      selection = clampRect(translateRect(drag.origin, dx, dy), viewport.w, viewport.h);
    } else if (drag.mode === "resize" && drag.origin && drag.handle) {
      selection = clampRect(resizeRect(drag.origin, drag.handle, point), viewport.w, viewport.h);
    } else if (drag.mode === "draw" && drag.annotation) {
      const annotation = drag.annotation;
      if (annotation.kind === "freehand" || annotation.kind === "highlight" || annotation.kind === "eraser") {
        annotation.points = [...annotation.points, point];
      }
      annotation.end = point;
      drag = { ...drag };
      scheduleDraw();
    } else if (drag.mode === "moveAnnotation" && drag.originAnnotation) {
      const area = selection;
      if (!area) return;
      const dx = point.x - drag.anchor.x;
      const dy = point.y - drag.anchor.y;
      if (dx === 0 && dy === 0) return;
      const origin = drag.originAnnotation;
      const moved = clampMoveDelta(annotationBounds(origin, area), area, dx, dy);
      if (moved.x === 0 && moved.y === 0) return;
      if (!drag.historyPushed) {
        pushHistory();
        drag.historyPushed = true;
      }
      annotations = annotations.map((item) =>
        item.id === origin.id ? translateAnnotation(origin, moved.x, moved.y) : item,
      );
      drag = { ...drag };
      scheduleDraw();
    } else if (drag.mode === "resizeAnnotation" && drag.originAnnotation && drag.handle) {
      const area = selection;
      if (!area) return;
      const origin = drag.originAnnotation;
      const handle = drag.handle as Handle;
      if (!drag.historyPushed) {
        pushHistory();
        drag.historyPushed = true;
      }
      annotations = annotations.map((item) =>
        item.id === origin.id ? resizedAnnotation(origin, handle, point, area) : item,
      );
      drag = { ...drag };
      scheduleDraw();
    }
  }

  function onPointerUp() {
    const current = drag;
    drag = null;
    if (!current) return;
    if (current.mode === "create") {
      const point = cursor;
      const moved = point
        ? Math.hypot(point.x - current.anchor.x, point.y - current.anchor.y)
        : Number.POSITIVE_INFINITY;
      if (moved < 4 && clickCandidate) {
        selection = clickCandidate;
        pendingProbePoint = null;
        clearHover();
      } else if (selection && (selection.w < 1 || selection.h < 1)) {
        selection = null;
      }
      // M11.6：scroll / ocr 热键入口 = 覆盖层 + 框选完成即自动开始对应流程。
      if (!pinEdit && selection) {
        if (entryMode === "scroll") {
          void startScrollCapture();
        } else if (entryMode === "ocr" || (ocr.open && ocr.reselect)) {
          void runOcr();
        }
      }
    }
    if (current.mode === "draw" && current.annotation) {
      const annotation = current.annotation;
      if (annotation.kind === "bubble") {
        // 气泡先拖出主体矩形，再弹出文字输入；提交文字时落表。
        const rect = normRect(annotation.start, annotation.end);
        if (rect.w >= 2 && rect.h >= 2) void openBubbleText(rect);
      } else if (!isDegenerate(annotation)) {
        pushHistory();
        annotations = [...annotations, annotation];
        bumpHint();
      }
    }
    clickCandidate = null;
    scheduleDraw();
  }

  function makeAnnotation(kind: ToolKind, start: Point): Annotation {
    const annotation: Annotation = {
      id: serial++,
      kind,
      start,
      end: start,
      points: kind === "freehand" || kind === "highlight" || kind === "eraser" ? [start] : [],
      text: "",
      rotation: 0,
      style: {
        color,
        lineWidth,
        filled: false,
        dashed,
        fontSize,
        bold,
        fontFamily: snipPrefs.annotation.fontFamily,
        block: snipPrefs.annotation.mosaicBlock,
        blurRadius,
        feather,
        opacity,
        arrowStyle,
        smooth,
      },
      z: annotations.reduce((max, item) => Math.max(max, item.z), 0) + 1,
    };
    if (kind === "eraser") {
      // 智能擦除：落笔取起点底图像素色，之后整条轨迹都用这个颜色覆盖。
      const sampled = sampleBackdropColor(backdrop, start, scale);
      if (sampled) annotation.style.color = formatHex(sampled.r, sampled.g, sampled.b);
    }
    return annotation;
  }

  async function openText(point: Point) {
    textEdit = { x: point.x, y: point.y, value: "" };
    await tick();
    textInputEl?.focus();
  }

  async function openBubbleText(rect: Rect) {
    textEdit = { x: rect.x + 8, y: rect.y + 8, value: "", rect };
    await tick();
    textInputEl?.focus();
  }

  function submitText() {
    const edit = textEdit;
    textEdit = null;
    if (!edit || edit.value.trim().length === 0) return;
    if (edit.targetId !== undefined) {
      if (!annotations.some((item) => item.id === edit.targetId)) return;
      pushHistory();
      annotations = annotations.map((item) =>
        item.id === edit.targetId ? { ...item, text: edit.value } : item,
      );
      return;
    }
    if (edit.rect) {
      pushHistory();
      const annotation = makeAnnotation("bubble", { x: edit.rect.x, y: edit.rect.y });
      annotation.end = { x: edit.rect.x + edit.rect.w, y: edit.rect.y + edit.rect.h };
      annotation.text = edit.value;
      annotations = [...annotations, annotation];
      bumpHint();
      return;
    }
    pushHistory();
    const annotation = makeAnnotation("text", { x: edit.x, y: edit.y });
    annotation.text = edit.value;
    annotations = [...annotations, annotation];
    bumpHint();
  }

  function addNumber(point: Point) {
    pushHistory();
    const annotation = makeAnnotation("number", point);
    annotation.text = String(nextNumber(annotations));
    annotations = [...annotations, annotation];
    bumpHint();
  }

  /** 水印：按当前文字 / 透明度 / 九宫格位置落一条（位置在合成时相对输出区域算）。 */
  function addWatermark(point: Point) {
    pushHistory();
    const annotation = makeAnnotation("watermark", point);
    annotation.text = watermarkText.trim() || DEFAULT_WATERMARK;
    annotation.anchor = anchor;
    annotation.style.opacity = opacity;
    annotations = [...annotations, annotation];
    bumpHint();
  }

  /** 贴纸：选文件 → 校验格式 / 体积 → 解码校验尺寸 → 等比居中放入选区并选中。 */
  async function onStickerFile(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = "";
    if (!file) return;
    const metaError = stickerFileError({ name: file.name, type: file.type, size: file.size });
    if (metaError) {
      notify(metaError, 6000);
      return;
    }
    const area = selection;
    if (!area) {
      notify("请先框选区域再添加贴纸", 5000);
      return;
    }
    let dataUrl = "";
    try {
      dataUrl = await readFileAsDataUrl(file);
    } catch {
      notify("无法读取贴纸图片", 5000);
      return;
    }
    const image = await preloadSticker(dataUrl);
    if (!image) {
      notify("贴纸仅支持 PNG / JPEG 图片", 6000);
      return;
    }
    const sizeError = stickerSizeError(image.naturalWidth, image.naturalHeight);
    if (sizeError) {
      notify(sizeError, 6000);
      return;
    }
    const rect = fitStickerRect(area, image.naturalWidth, image.naturalHeight, scale);
    pushHistory();
    const annotation = makeAnnotation("sticker", { x: rect.x, y: rect.y });
    annotation.end = { x: rect.x + rect.w, y: rect.y + rect.h };
    annotation.image = dataUrl;
    annotations = [...annotations, annotation];
    selectedId = annotation.id;
    tool = "select";
    bumpHint();
    notify("已添加贴纸 · 拖四角缩放 / 移动", 4000);
  }

  function readFileAsDataUrl(file: File): Promise<string> {
    return new Promise((resolve, reject) => {
      const reader = new FileReader();
      reader.onload = () => resolve(typeof reader.result === "string" ? reader.result : "");
      reader.onerror = () => reject(reader.error ?? new Error("读取失败"));
      reader.readAsDataURL(file);
    });
  }

  /** 压平前确保所有贴纸图片已解码（历史重开时图片是异步加载的）。 */
  async function ensureStickersLoaded(): Promise<void> {
    const sources = annotations
      .filter((item) => item.kind === "sticker" && item.image)
      .map((item) => item.image as string);
    if (sources.length > 0) await Promise.all(sources.map((source) => preloadSticker(source)));
  }

  function snapshot(): Snapshot {
    return takeSnapshot(selection, annotations);
  }

  function pushHistory() {
    undoStack = record(undoStack, snapshot());
    redoStack = [];
  }

  function undo() {
    const step = undoHistory(undoStack, redoStack, snapshot());
    if (!step) return;
    undoStack = step.undoStack;
    redoStack = step.redoStack;
    annotations = step.current.annotations;
    selection = step.current.selection;
    multiRegions = [];
    selectedId = annotations.some((item) => item.id === selectedId) ? selectedId : null;
  }

  function redo() {
    const step = redoHistory(undoStack, redoStack, snapshot());
    if (!step) return;
    undoStack = step.undoStack;
    redoStack = step.redoStack;
    annotations = step.current.annotations;
    selection = step.current.selection;
    multiRegions = [];
    selectedId = annotations.some((item) => item.id === selectedId) ? selectedId : null;
  }

  function clearAll() {
    if (annotations.length === 0) return;
    pushHistory();
    annotations = [];
    selectedId = null;
  }

  function removeLast() {
    if (annotations.length === 0) return;
    pushHistory();
    const removed = annotations[annotations.length - 1];
    annotations = annotations.slice(0, -1);
    if (removed.id === selectedId) selectedId = null;
  }

  /** 删除选中标注（先记撤销快照）。 */
  function deleteSelected() {
    const id = selectedId;
    if (id === null || !annotations.some((item) => item.id === id)) return;
    pushHistory();
    annotations = deleteAnnotation(annotations, id);
    selectedId = null;
  }

  /** 工具栏颜色：有选中对象时改它的颜色（可撤销），否则改新标注默认色。 */
  function applyColor(next: string) {
    const target = selectedAnnotation;
    if (!target) {
      color = next;
      return;
    }
    pushHistory();
    annotations = updateAnnotationStyle(annotations, target.id, { color: next });
  }

  /** 工具栏线宽：有选中对象时改它的线宽（可撤销），否则改新标注默认值。 */
  function applyLineWidth(next: number) {
    const target = selectedAnnotation;
    if (!target) {
      lineWidth = next;
      return;
    }
    pushHistory();
    annotations = updateAnnotationStyle(annotations, target.id, { lineWidth: next });
  }

  /** 工具栏字号：有选中对象时改它的字号（可撤销），否则改新标注默认值。 */
  function applyFontSize(next: number) {
    const target = selectedAnnotation;
    if (!target) {
      fontSize = next;
      return;
    }
    pushHistory();
    annotations = updateAnnotationStyle(annotations, target.id, { fontSize: next });
  }

  function duplicateSelected() {
    const id = selectedId;
    if (id === null || !annotations.some((item) => item.id === id)) return;
    const newId = serial++;
    const next = duplicateAnnotation(annotations, id, newId, 12, 12, selection);
    if (next === annotations) return;
    pushHistory();
    annotations = next;
    selectedId = newId;
    scheduleDraw();
  }

  function raiseSelected() {
    const id = selectedId;
    if (id === null) return;
    const next = raiseAnnotation(annotations, id);
    if (next === annotations) return;
    pushHistory();
    annotations = next;
    scheduleDraw();
  }

  function lowerSelected() {
    const id = selectedId;
    if (id === null) return;
    const next = lowerAnnotation(annotations, id);
    if (next === annotations) return;
    pushHistory();
    annotations = next;
    scheduleDraw();
  }

  /** M24 D8：方向键微调 —— 选中标注对象优先；否则有选区时移动选区；无选区无选中忽略。 */
  function nudge(dx: number, dy: number) {
    if (busy) return;
    if (selectedAnnotation && selection) {
      const next = nudgeAnnotation(selectedAnnotation, dx, dy, selection);
      if (!next) return;
      pushHistory();
      annotations = annotations.map((item) => (item.id === next.id ? next : item));
      scheduleDraw();
      return;
    }
    if (!selection || pinEdit || historyEdit) return;
    selection = nudgeSelection(selection, dx, dy, viewport);
    scheduleDraw();
  }

  /** 选择工具下双击 text / bubble：打开文字输入框预填现有文字，提交后更新该对象。 */
  function onDoubleClick(event: MouseEvent) {
    if (tool !== "select" || !selection) return;
    const point = pointOf(event);
    const hit = hitAnnotation(annotations, point, selection);
    if (!hit || (hit.kind !== "bubble" && hit.kind !== "text")) return;
    selectedId = hit.id;
    const rect = hit.kind === "bubble" ? normRect(hit.start, hit.end) : null;
    textEdit = {
      x: rect ? rect.x + 8 : hit.start.x,
      y: rect ? rect.y + 8 : hit.start.y,
      value: hit.text,
      targetId: hit.id,
    };
    void tick().then(() => textInputEl?.focus());
  }

  function bumpHint() {
    if (hintTier !== 0) return;
    hintTier = 1;
    writeHintTier(hintTier);
  }

  function cycleHint() {
    hintTier = nextHintTier(hintTier);
    writeHintTier(hintTier);
  }

  function toggleKeyHints() {
    showKeyHints = !showKeyHints;
    writeKeyHintsVisible(showKeyHints);
  }

  function fullScreenRect(): Rect {
    return { x: 0, y: 0, w: viewport.w, h: viewport.h };
  }

  /** Shift+Tab：按前后序在窗口间循环，直接选中该窗口 frame（Dock 取贴边带）。 */
  function cycleToWindow(step: number) {
    targetLayer = "window";
    multiRegions = [];
    const index = cycleWindow(windows, windowIndex, step);
    windowIndex = index;
    if (index === null) return;
    const target = windows[index];
    const center = { x: target.x + target.w / 2, y: target.y + target.h / 2 };
    const anchor = target.dock
      ? cursor ?? { x: viewport.w / 2, y: viewport.h - 1 }
      : center;
    const rect = selectionForWindow(target, anchor, viewport);
    if (!rect) return;
    selection = rect;
    clearHover();
    notify(`窗口 ${index + 1}/${windows.length} · ${target.owner || target.title || "窗口"}`, 1800);
  }

  /** Tab：切换控件层 / 窗口层（默认窗口层；控件无效 / 无权限时命中回退窗口）。 */
  function toggleTargetLayer() {
    targetLayer = nextTargetLayer(targetLayer);
    windowIndex = null;
    pendingProbePoint = null;
    clearHover();
    if (cursor) {
      updateHover(cursor);
      scheduleControlProbe(cursor);
      scheduleDraw();
    }
    notify(
      targetLayer === "control"
        ? axPermission === false
          ? "控件层 · 无辅助功能权限，回退窗口层 · Tab 切回窗口"
          : "控件层 · Tab 切回窗口"
        : "窗口层 · Tab 切到控件",
      1800,
    );
  }

  /** Shift+click：当前层命中区域加入多选（toggle）；0 个清空 / 1 个回单选 / ≥2 个进入多选。 */
  async function shiftSelectAt(point: Point) {
    if (multiPending || busy || pinEdit || historyEdit || scroll || ocr.open) return;
    multiPending = true;
    try {
      let control = cachedControl(point);
      if (targetLayer === "control" && !control && axPermission !== false) {
        try {
          const probed = await fetchControlAt({ sessionId, displayId, point });
          probeSeq += 1;
          hoverControl = probed;
          control = controlAtPoint(probed, point);
        } catch (error) {
          console.warn("控件探测失败（Shift 多选回退窗口）", error);
        }
      }
      const hit = resolveTarget(windows, control, point, viewport, targetLayer);
      if (!hit) return;
      const next = toggleMultiSelection(multiRegions, selection, hit.rect, viewport);
      multiRegions = next.regions;
      selection = next.selection;
      selectedId = null;
      pendingProbePoint = null;
      clearHover();
      if (next.regions.length >= 2) {
        notify(`已选 ${next.regions.length} 个区域 · Enter 拼合 · Esc 清空`, 2600);
      } else if (!next.selection) {
        notify("已清空多选", 1400);
      }
    } finally {
      multiPending = false;
      scheduleDraw();
    }
  }

  /** Enter / 多选条「拼合截图」：调后端按编号顺序抓屏 → 竖向拼合 → 保存/复制/历史。 */
  async function captureMulti() {
    if (busy || multiRegions.length < 2 || pinEdit || historyEdit || scroll || ocr.open || quickActions) return;
    busy = true;
    try {
      await captureRegions({ sessionId, displayId, regions: multiRegions });
      // 成功后后端已关闭覆盖层并结束会话；窗口若仍在（异常兜底）保持 busy 防止重复提交。
    } catch (error) {
      console.error("多选区抓取失败", error);
      busy = false;
      notify(`多选区抓取失败：${String(error)}`, 9000);
    }
  }

  async function pickColor(point: Point) {
    const sampled = sampleBackdropColor(backdrop, point, scale);
    if (!sampled) return;
    const hex = formatHex(sampled.r, sampled.g, sampled.b);
    color = hex;
    await copyText(hex);
    pickColorHex = hex;
    notify("color", 12000);
  }

  /** 覆盖层底部 toast（取色 / OCR / 上传 / 贴图结果共用；长文案可换行）。 */
  function notify(message: string, ms = 6000) {
    pickToast = message;
    if (toastTimer) window.clearTimeout(toastTimer);
    toastTimer = window.setTimeout(() => {
      toastTimer = undefined;
      pickToast = null;
      pickColorHex = null;
    }, ms);
  }

  function finishPickToast() {
    pickToast = null;
    pickColorHex = null;
  }

  /** 取色写剪贴板：优先后端 write_text（覆盖层 webview 实测拿不到 key 状态），
   * 后端失败再退 navigator.clipboard / execCommand。复制后覆盖层保持打开。 */
  async function copyText(text: string) {
    try {
      await copyOverlayText(text);
      copyPath = "backend.write_text";
      return;
    } catch (error) {
      console.warn("后端写剪贴板失败，回退 webview", error);
    }
    try {
      await navigator.clipboard.writeText(text);
      copyPath = "navigator.clipboard";
      return;
    } catch (error) {
      console.warn("navigator.clipboard 不可用，回退 execCommand", error);
    }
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
      copyPath = "execCommand";
    } catch (error) {
      copyPath = "failed";
      console.error("写剪贴板失败", error);
    } finally {
      area.remove();
    }
  }

  // -------------------------------------------------------------------------
  // OCR 结果面板（M11.1 / M11.2 UI 接线）：识别 → 复制 / 贴图 / 返回标注 / 隐私打码
  // -------------------------------------------------------------------------

  /**
   * 对当前选区跑本地 OCR；无选区时自动全屏（⌘O 语义）。
   * 选区发请求前锁定并记在 ocr.selection 里（面板打开期间画布不可改选区，像素框才对得上）。
   */
  async function runOcr(targetOverride?: Rect) {
    if (busy || scroll || pinEdit) return;
    if (ocr.open && ocr.phase === "running") return;
    const target = targetOverride ?? selection ?? fullScreenRect();
    if (!selection) {
      selection = target;
      multiRegions = [];
      pendingProbePoint = null;
      clearHover();
    }
    busy = true;
    ocrApplied = false;
    if (!ocr.open) {
      ocrPrevFocus = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    }
    ocr = ocrFlowReduce(ocr, { type: "start", selection: { ...target } });
    const runId = ocr.runId;
    const options = requestOptions(ocr);
    await ensureStickersLoaded();
    await tick();
    // B8：面板打开后焦点移入面板（随后由窗口 keydown 统一处理 ⌘C / ⌘A / Enter / Esc）。
    document.querySelector<HTMLElement>(".ocr-panel")?.focus({ preventScroll: true });
    await nextPaint();
    try {
      const payload = flattenSelection(backdrop, target, annotations, scale);
      const result = await ocrRegion({
        sessionId,
        displayId,
        rect: target,
        annotations,
        cropPngBase64: payload,
        options,
      });
      ocr = ocrFlowReduce(ocr, {
        type: "finish",
        runId,
        result,
        message:
          result.blocks.length === 0 && (result.barcodes?.length ?? 0) === 0
            ? "没有识别到文字或二维码"
            : "",
      });
    } catch (error) {
      console.error("OCR 失败", error);
      ocr = ocrFlowReduce(ocr, { type: "fail", runId, message: String(error) });
    }
    busy = false;
    // `snip.ocrPinResult`：识别到文字后自动走面板「贴图」同一路径（按选区原位贴图，source_text = OCR 全文）。
    if (
      snipPrefs.ocrPinResult &&
      ocr.open &&
      ocr.phase === "done" &&
      (ocr.result?.text.trim().length ?? 0) > 0
    ) {
      void pinOcrResult();
    }
  }

  async function copyOcrAll() {
    const result = ocr.result;
    if (!result || result.text.trim().length === 0) {
      notify("没有可复制的文字", 3000);
      return;
    }
    await copyText(result.text);
    notify(`已复制全部文字 · ${result.blocks.length} 块 / ${result.text.length} 字`, 5000);
  }

  async function copyOcrBlock(text: string) {
    await copyText(text);
    const preview = text.length > 36 ? `${text.slice(0, 36)}…` : text;
    notify(`已复制：${preview}`, 4000);
  }

  /** 贴图结果：按选区原位贴到屏幕（贴图 source_text = OCR 全文，供 ⌘⇧C 复制来源）。 */
  async function pinOcrResult() {
    const state = ocr;
    const result = state.result;
    if (!state.open || !state.selection || !result || busy) return;
    busy = true;
    try {
      await ensureStickersLoaded();
      const payload = flattenSelection(backdrop, state.selection, annotations, scale);
      const id = await pinFromSelection({
        sessionId,
        displayId,
        rect: state.selection,
        annotations,
        cropPngBase64: payload,
        sourceText: result.text.length > 0 ? result.text : null,
      });
      notify(`已贴图 · id=${id} · 空格可再标注`, 5000);
    } catch (error) {
      console.error("贴图结果失败", error);
      notify(`贴图失败：${String(error)}`, 9000);
    }
    busy = false;
  }

  function returnToAnnotation() {
    ocr = ocrFlowReduce(ocr, { type: "close" });
    ocrApplied = false;
    restoreOcrFocus();
    notify("已返回标注 · 选工具或拖拽继续编辑", 3500);
  }

  function closeOcrPanel() {
    ocr = ocrFlowReduce(ocr, { type: "close" });
    ocrApplied = false;
    restoreOcrFocus();
  }

  /** B8：关闭 OCR 面板后把焦点还给打开前的位置（默认画布）。 */
  function restoreOcrFocus() {
    const previous = ocrPrevFocus;
    ocrPrevFocus = null;
    if (previous && previous.isConnected) previous.focus({ preventScroll: true });
    else canvasEl?.focus({ preventScroll: true });
  }

  /**
   * 面板内选区对应的 OCR 正文（M23 B8）：只取文本块正文，绝不含标题 / 计数 / 按钮 / 隐私候选等 UI 文本。
   * - ⌘A 选中的隐藏正文镜像 → 直接返回其文本（= 各文本块以换行拼接）；
   * - 手工拖选 → 只收集与选区相交的 `.ocr-block-text` 片段（不复制行号 / 置信度 / 复制按钮）；
   * - 选区不在面板内或为空 → 空串（调用方回退到复制全部正文）。
   */
  function selectedOcrText(): string {
    const panel = document.querySelector(".ocr-panel");
    const selection = window.getSelection();
    if (!panel || !selection || selection.rangeCount === 0 || selection.isCollapsed) return "";
    const range = selection.getRangeAt(0);
    const source = panel.querySelector<HTMLElement>("[data-ocr-text-source]");
    if (source && source.contains(range.startContainer) && source.contains(range.endContainer)) {
      return source.textContent ?? "";
    }
    if (!panel.contains(range.commonAncestorContainer)) return "";
    const parts: string[] = [];
    panel.querySelectorAll<HTMLElement>(".ocr-block-text").forEach((el) => {
      if (!range.intersectsNode(el)) return;
      const piece = document.createRange();
      piece.selectNodeContents(el);
      if (range.compareBoundaryPoints(Range.START_TO_START, piece) > 0) {
        piece.setStart(range.startContainer, range.startOffset);
      }
      if (range.compareBoundaryPoints(Range.END_TO_END, piece) < 0) {
        piece.setEnd(range.endContainer, range.endOffset);
      }
      const text = piece.toString();
      if (text) parts.push(text);
    });
    return parts.join("\n");
  }

  function selectOcrPanelText(): void {
    const source = document.querySelector<HTMLElement>(".ocr-panel [data-ocr-text-source]");
    if (!source) return;
    const selection = window.getSelection();
    selection?.removeAllRanges();
    const range = document.createRange();
    range.selectNodeContents(source);
    selection?.addRange(range);
  }

  /** 改单行 / 倍率：更新会话选项；已有结果且不在重选中 → 同选区自动重跑。 */
  function setOcrOptions(patch: Partial<OcrUiOptions>) {
    const before = ocr;
    ocr = ocrFlowReduce(ocr, { type: "setOptions", patch });
    if (ocr === before) return;
    if (ocr.open && ocr.phase === "done" && !ocr.reselect && ocr.selection) {
      void runOcr(ocr.selection);
    }
  }

  function toggleOcrContinuous() {
    ocr = ocrFlowReduce(ocr, { type: "toggleContinuous" });
  }

  function reselectOcr() {
    ocr = ocrFlowReduce(ocr, { type: "reselect" });
  }

  /** 一键全部马赛克：按候选块级框生成马赛克标注（可撤销）；调用方已二次确认。 */
  function applyPrivacyMosaic() {
    const state = ocr;
    const result = state.result;
    if (!state.open || !state.selection || !result || ocrApplied) return;
    const startZ = annotations.reduce((max, item) => Math.max(max, item.z), 0) + 1;
    const additions = privacyMosaicAnnotations(
      result.candidates,
      state.selection,
      scale,
      () => serial++,
      startZ,
      snipPrefs.annotation.mosaicBlock,
    );
    if (additions.length === 0) {
      notify("没有可应用的隐私候选", 3000);
      return;
    }
    pushHistory();
    annotations = [...annotations, ...additions];
    ocrApplied = true;
    bumpHint();
    notify(`已应用 ${additions.length} 块马赛克（块级框 · ⌘Z 可撤销）`, 5000);
  }

  /** 上传当前选区：压平 → 落盘 → upload.json 脚本 → 按 format 写剪贴板。 */
  async function uploadCurrent() {
    const selected = selection;
    if (!selected || uploading || busy || scroll || pinEdit) return;
    uploading = true;
    notify("正在上传…", 1500);
    await ensureStickersLoaded();
    try {
      const payload = flattenSelection(backdrop, selected, annotations, scale);
      const result = await uploadSelection({
        sessionId,
        displayId,
        rect: selected,
        annotations,
        cropPngBase64: payload,
      });
      const preview =
        result.copied.length > 90 ? `${result.copied.slice(0, 90)}…` : result.copied;
      notify(`上传成功（${result.format}）· 已复制：${preview}`, 9000);
    } catch (error) {
      console.error("上传失败", error);
      notify(`上传失败：${String(error)}`, 10000);
    }
    uploading = false;
  }

  function parsePoint(): Point | null {
    const raw = params.get("point");
    if (!raw) return null;
    const parts = raw.split(",").map((value) => Number.parseFloat(value.trim()));
    if (parts.length !== 2 || !Number.isFinite(parts[0]) || !Number.isFinite(parts[1])) return null;
    return { x: parts[0], y: parts[1] };
  }

  function mouseEvent(type: string, point: Point): PointerEvent {
    return new PointerEvent(type, {
      clientX: point.x,
      clientY: point.y,
      button: 0,
      buttons: type === "pointerdown" ? 1 : 0,
      bubbles: true,
    });
  }

  async function runAutotest() {
    void runAutotestDrive(
      {
        ready: () => backdrop !== null,
        select: (rect) => (selection = rect),
        clear: () => (annotations = []),
        append: (item) => {
          pushHistory();
          annotations = [...annotations, item];
        },
        nextId: () => serial++,
        dispatchKey: (key, modifiers) =>
          window.dispatchEvent(
            new KeyboardEvent("keydown", {
              key,
              metaKey: modifiers.meta === true,
              shiftKey: modifiers.shift === true,
            }),
          ),
        setUndoBadge: (text) => (lastUndo = text),
        commit,
        windows: () => windows,
        hoverId: () => hoverWindow?.id ?? null,
        mouseMove: (point) =>
          window.dispatchEvent(mouseEvent("pointermove", point)),
        mouseDown: (point) => canvasEl?.dispatchEvent(mouseEvent("pointerdown", point)),
        mouseUp: () => window.dispatchEvent(mouseEvent("pointerup", { x: 0, y: 0 })),
        setTool: (kind) => (tool = kind),
        currentColor: () => color,
        copyPath: () => copyPath,
        viewport: () => viewport,
        count: () => annotations.length,
      },
      autotest ?? "",
      parsePoint(),
    );
  }

  function onKeyDown(event: KeyboardEvent) {
    if (sheetKind) return;
    if (isCountdown) {
      // M23 B6：倒计时阶段 Esc 直接取消（与「取消（Esc）」按钮同路径）。
      if (event.key === "Escape") {
        event.preventDefault();
        void cancel();
      }
      return;
    }
    if (textEdit) return;
    // 快速动作条打开期间（M23 B9）：Esc 关闭退出、1–9 触发对应动作、↑↓ 在动作间移动，其余键不穿透。
    if (quickActions) {
      if (event.key === "Escape") {
        event.preventDefault();
        void closeQuickActions();
        return;
      }
      if (event.metaKey || event.ctrlKey || event.altKey) return;
      if (/^[1-9]$/.test(event.key)) {
        const entry = quickActionForDigit(quickActions.openWith, Number(event.key));
        if (!entry) return;
        event.preventDefault();
        if (entry.kind === "close") void closeQuickActions();
        else void runQuickAction(entry.kind);
        return;
      }
      if (event.key === "ArrowDown" || event.key === "ArrowUp") {
        event.preventDefault();
        const buttons = Array.from(
          quickCardEl?.querySelectorAll<HTMLButtonElement>(".qbtn:not(:disabled)") ?? [],
        );
        if (buttons.length === 0) return;
        const current = buttons.indexOf(document.activeElement as HTMLButtonElement);
        const next =
          event.key === "ArrowDown"
            ? current < 0 || current === buttons.length - 1
              ? 0
              : current + 1
            : current <= 0
              ? buttons.length - 1
              : current - 1;
        buttons[next].focus({ preventScroll: true });
        return;
      }
      return;
    }
    if (event.key === "Shift") shiftHeld = true;
    // 滚动截图期间只响应停止 / 关闭，避免误触改选区或提交。
    if (scroll) {
      if (event.key === "Escape") {
        event.preventDefault();
        if (scroll.phase === "running") void stopScroll();
        else void cancel();
      } else if (event.key === "Enter") {
        event.preventDefault();
        if (scroll.phase === "done") void cancel();
        else void finishScroll();
      }
      return;
    }
    // OCR 结果面板打开期间（M23 B8）：⌘C 复制选中/全部、⌘A 全选面板文本、Enter 确认/复制、Esc 只关面板。
    if (ocr.open) {
      const key = event.key.toLowerCase();
      const meta = event.metaKey || event.ctrlKey;
      if (event.key === "Escape") {
        event.preventDefault();
        if (ocr.reselect) ocr = ocrFlowReduce(ocr, { type: "cancelReselect" });
        else closeOcrPanel();
        return;
      }
      if (meta && key === "c") {
        event.preventDefault();
        const selected = selectedOcrText();
        if (selected) void copyOcrBlock(selected);
        else void copyOcrAll();
        return;
      }
      if (meta && key === "a") {
        event.preventDefault();
        selectOcrPanelText();
        return;
      }
      if (event.key === "Enter") {
        const target = event.target as HTMLElement | null;
        if (target?.closest("button, input, textarea, select, a, [contenteditable='true']")) return;
        event.preventDefault();
        if (ocr.phase === "done" && (ocr.result?.text.trim().length ?? 0) > 0) void copyOcrAll();
        else if (ocr.phase === "done") notify("没有可复制的文字", 3000);
        return;
      }
      return;
    }
    // Esc 优先级（快速动作条 / 滚动 / OCR 上面已处理）：选中标注 > 清空多选 > 取消截图。
    if (event.key === "Escape") {
      const action = escapeAction({ selectedId, multiCount: multiRegions.length });
      if (action === "deselect") {
        event.preventDefault();
        selectedId = null;
        scheduleDraw();
        return;
      }
      if (action === "clearMulti") {
        event.preventDefault();
        multiRegions = [];
        clearHover();
        scheduleDraw();
        return;
      }
    }
    const action = resolveKey({
      key: event.key,
      meta: event.metaKey || event.ctrlKey,
      shift: event.shiftKey,
    });
    if (!action) return;
    event.preventDefault();
    switch (action.type) {
      case "undo":
        undo();
        break;
      case "redo":
        redo();
        break;
      case "clear":
        clearAll();
        break;
      case "copyImage":
        // M23 B6：⌘C 复制图像（走仅复制提交：写图像剪贴板）。
        void commit(undefined, true);
        break;
      case "save":
        void commit();
        break;
      case "toggleHints":
        toggleKeyHints();
        break;
      case "delete":
        if (selectedId !== null && annotations.some((item) => item.id === selectedId)) {
          deleteSelected();
        } else {
          removeLast();
        }
        break;
      case "duplicate":
        duplicateSelected();
        break;
      case "raiseZ":
        raiseSelected();
        break;
      case "lowerZ":
        lowerSelected();
        break;
      case "cancel":
        void cancel();
        break;
      case "commit":
        if (multiRegions.length >= 2) void captureMulti();
        else void commit();
        break;
      case "copyOnly":
        void commit(undefined, true);
        break;
      case "move":
        tool = null;
        selectedId = null;
        break;
      case "selectAll":
        selection = fullScreenRect();
        multiRegions = [];
        clearHover();
        break;
      case "fullScreen":
        selection = fullScreenRect();
        multiRegions = [];
        clearHover();
        void commit(fullScreenRect());
        break;
      case "ocr":
        void runOcr();
        break;
      case "windowCycle":
        cycleToWindow(event.shiftKey ? -1 : 1);
        break;
      case "layerToggle":
        toggleTargetLayer();
        break;
      case "saveAs":
        void saveAs();
        break;
      case "scroll":
        void startScrollCapture();
        break;
      case "sticker":
        stickerInputEl?.click();
        break;
      case "upload":
        void uploadCurrent();
        break;
      case "nudge":
        nudge(action.dx * action.step, action.dy * action.step);
        break;
      case "tool":
        tool = action.tool;
        if (action.tool !== "select") selectedId = null;
        break;
    }
  }

  /** 两帧后再继续：确保透明化已经真的上屏（否则首段会截到工具栏 / 背景图）。 */
  function nextPaint(): Promise<void> {
    return new Promise((resolve) => {
      requestAnimationFrame(() => resolve());
    });
  }

  /**
   * 滚动截图：先把覆盖层清空（窗口保留、鼠标穿透在后端打开），再由后端逐段抓取拼接。
   * Esc 走 `snip_scroll_stop`，后端会保留已抓到的段照常落盘。
   */
  async function startScrollCapture() {
    const selected = selection;
    if (!selected || busy || scroll || ocr.open || pinEdit) return;
    busy = true;
    scroll = {
      phase: "running",
      status: "",
      mode: snipPrefs.scrollMode,
      segments: 0,
      heightPt: 0,
      pixelW: 0,
      pixelH: 0,
      stitchedHeight: null,
      path: "",
      reason: "",
      message: "正在逐段抓取并拼接…",
    };
    await tick();
    await nextPaint();
    await nextPaint();
    try {
      const result = await scrollCapture({ sessionId, displayId, rect: selected });
      scroll = {
        phase: "done",
        status: result.status ?? "success",
        mode: result.mode ?? snipPrefs.scrollMode,
        segments: result.segments,
        heightPt: result.heightPt,
        pixelW: result.pixelW,
        pixelH: result.pixelH,
        stitchedHeight: result.stitchedHeight ?? result.pixelH,
        path: result.path,
        reason: result.reason,
        message: result.message,
      };
    } catch (error) {
      console.error("滚动截图失败", error);
      scroll = {
        phase: "done",
        status: "failed",
        mode: snipPrefs.scrollMode,
        segments: 0,
        heightPt: 0,
        pixelW: 0,
        pixelH: 0,
        stitchedHeight: null,
        path: "",
        reason: "failed",
        message: `滚动截图失败：${String(error)}`,
      };
    }
    busy = false;
  }

  async function stopScroll() {
    try {
      await scrollStop();
    } catch (error) {
      console.error("停止滚动截图失败", error);
    }
  }

  async function finishScroll() {
    try {
      await scrollFinish();
    } catch (error) {
      console.error("完成滚动截图失败", error);
    }
  }

  function dismissScroll() {
    scroll = null;
  }

  /** 抓取期间的进度卡片：落在选区里就会被截进去，所以与选区相交时直接不显示。 */
  const scrollCardStyle = $derived.by(() => {
    const cardWidth = 440;
    // 完成态卡片有状态条 + 3 行文案 + 操作行，按 176 估高避免底边被裁。
    const cardHeight = 214;
    const left = Math.min(Math.max(16, viewport.w / 2 - cardWidth / 2), Math.max(16, viewport.w - cardWidth - 16));
    const top = Math.max(16, viewport.h - cardHeight - 26);
    const selected = selection;
    const overlaps =
      !!selected &&
      left < selected.x + selected.w &&
      left + cardWidth > selected.x &&
      top < selected.y + selected.h &&
      top + cardHeight > selected.y;
    if (scroll?.phase === "running" && overlaps) return "display:none";
    return `left:${left}px;top:${top}px;width:${cardWidth}px;`;
  });

  /** B9：关闭快速动作条后把焦点还给打开前的位置（默认画布）。 */
  function restoreQuickFocus() {
    const previous = quickPrevFocus;
    quickPrevFocus = null;
    quickFocused = null;
    if (previous && previous.isConnected) previous.focus({ preventScroll: true });
    else canvasEl?.focus({ preventScroll: true });
  }

  /** B9：打开后焦点移到主按钮，并标记原型焦点环。 */
  async function focusQuickPrimary() {
    await tick();
    const primary = quickCardEl?.querySelector<HTMLButtonElement>(".qbtn.primary");
    primary?.focus({ preventScroll: true });
    quickFocused = primary ? "open" : null;
  }

  async function openQuickActions(next: QuickActionsState) {
    quickPrevFocus = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    quickActions = next;
    await focusQuickPrimary();
  }

  /** M16.4：关闭快速动作条并退出覆盖层（不重复提交 / 不写历史）。 */
  async function closeQuickActions() {
    quickActions = null;
    restoreQuickFocus();
    try {
      await cancelSnip(sessionId);
    } catch (error) {
      console.error("关闭快速动作条失败", error);
      try {
        const { getCurrentWindow } = await import("@tauri-apps/api/window");
        await getCurrentWindow().close();
      } catch {
        // 非 Tauri 环境忽略。
      }
    }
  }

  /** 执行快速动作：失败只更新条内中文错误，不重复提交 / 不重复复制图像。 */
  async function runQuickAction(kind: QuickActionKind) {
    const current = quickActions;
    if (!current || quickActionBusy) return;
    quickActionBusy = kind;
    quickActions = { ...current, notice: "", error: "" };
    try {
      if (kind === "open") {
        await openSnipFile(current.path);
      } else if (kind === "reveal") {
        await revealSnipPath(current.path);
      } else if (kind === "copyPath") {
        await copySnipPath(current.path);
        quickActions = { ...current, notice: "已复制路径", error: "" };
      } else {
        await openSnipWith(current.path, current.openWith || null);
      }
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      quickActions = { ...current, notice: "", error: `操作失败：${message}` };
    } finally {
      quickActionBusy = null;
    }
  }

  async function cancel() {
    try {
      if (pinEdit && pinEditId !== null) {
        await cancelPinEdit(pinEditId);
        return;
      }
      if (historyEdit) {
        await cancelHistoryEdit(sessionId);
        return;
      }
      await cancelSnip(sessionId);
    } catch (error) {
      console.error("取消截图失败", error);
    }
  }

  /** M24 D8：⌘⇧S 另存为 —— 先选目录（取消不产生文件），再按保存口径写到所选目录。 */
  async function saveAs() {
    if (busy || scroll || ocr.open || pinEdit || historyEdit || quickActions) return;
    if (!selection) return;
    let directory: string | null;
    try {
      directory = await pickSaveDirectory();
    } catch (error) {
      console.error("打开保存位置选择器失败", error);
      notify(`打开保存位置选择器失败：${String(error)}`, 7000);
      return;
    }
    if (!directory) return;
    await commit(undefined, false, directory);
  }

  async function commit(rectOverride?: Rect, copyOnly = false, saveAsDir?: string) {
    const selected = rectOverride ?? selection;
    if (!selected || busy) return;
    busy = true;
    try {
      await ensureStickersLoaded();
      const payload = flattenSelection(backdrop, selected, annotations, scale);
      if (pinEdit && pinEditId !== null) {
        if (!payload) throw new Error("压平贴图结果失败");
        await commitPinEdit(pinEditId, payload);
        // 后端写完贴图会关闭再标注窗；这里再兜底关闭一次（非 Tauri 环境忽略）。
        try {
          const { getCurrentWindow } = await import("@tauri-apps/api/window");
          await getCurrentWindow().close();
        } catch (error) {
          console.warn("关闭贴图再标注窗失败", error);
        }
        return;
      }
      if (historyEdit) {
        await commitHistoryEdit({
          sessionId,
          annotations,
          cropPngBase64: payload,
        });
        try {
          const { getCurrentWindow } = await import("@tauri-apps/api/window");
          await getCurrentWindow().close();
        } catch (error) {
          console.warn("关闭历史标注窗失败", error);
        }
        return;
      }
      const result = await commitSnip({
        sessionId,
        displayId,
        rect: selected,
        annotations,
        cropPngBase64: payload,
        preset: outputPreset || null,
        copyOnly,
        saveAsDir: saveAsDir ?? null,
      });
      // M16.4：showQuickActions=true 且已落盘 → 覆盖层保持打开，显示快速动作条。
      const target = quickActionTarget(result, afterCapture);
      if (target) {
        await openQuickActions({ path: target.path, openWith: target.openWith, notice: "", error: "" });
        busy = false;
      }
    } catch (error) {
      console.error(pinEdit ? "贴图再标注提交失败" : "确认截图失败", error);
      if (pinEdit) notify(`保存贴图失败：${String(error)}`, 9000);
      busy = false;
    }
  }
</script>

<svelte:window
  onpointermove={onPointerMove}
  onpointerup={onPointerUp}
  onkeydown={onKeyDown}
  onresize={updateViewport}
/>

{#if sheetKind === "history"}
  <HistoryGallery demo={isMockMode && (demoView === "history-gallery" || demoView === "history")} />
{:else if sheetKind === "pin"}
  <PinManager demo={isMockMode && (demoView === "pin-manager" || demoView === "pins")} />
{:else if isMockMode && demoView === "pin-window"}
  <PinShowcase view="window" />
{:else if isMockMode && demoView === "pin-menu"}
  <PinShowcase view="menu" />
{:else if isMockMode && demoView === "spec"}
  <SnipSpec />
{:else if isCountdown}
  <div class="rd rd-snip snip-free overlay-root" data-od-id={A?.root}>
    {#if isMockMode && demoView}
      <div class="snip-desk" data-od-id={A?.desk} aria-hidden="true">
        <img class="snip-backdrop" src={mockDesktopImage()} alt="" />
      </div>
    {/if}
    <div class="countdown" data-od-id={A?.countdown}>
      {#if A?.menupop}
        <div class="menupop" style="left:44px;top:22px" aria-hidden="true" data-od-id={A.menupop}>
          <span>新建窗口<em>⌘N</em></span>
          <span class="on">截取区域<em>⌃⇧S</em></span>
          <span>截取窗口<em>⌃⇧W</em></span>
          <span>截取全屏<em>⌃⇧F</em></span>
          <span>滚动长截图<em>⌃⇧L</em></span>
          <span>OCR 识别<em>⌃⇧O</em></span>
          <span>贴图<em>⌃⇧P</em></span>
        </div>
      {/if}
      <div class="countdown-card" data-od-id={A?.cdCard}>
        {#key countdownDigit}
          <div class="cd-num" data-od-id={A?.cdNum}>{countdownDigit}</div>
        {/key}
        <div class="cd-copy" data-od-id={A?.cdCopy}>延时截图 · 现在可以打开菜单 / 悬浮层</div>
        <div class="cd-hint" data-od-id={A?.cdHint}>倒计时结束后自动抓屏</div>
        <button type="button" class="cd-cancel" onclick={() => void cancel()}>取消（Esc）</button>
      </div>
      <div class="delay-seg" role="group" aria-label="延时秒数" data-od-id={A?.delaySeg}>
        {#each [3, 5, 10] as seconds (seconds)}
          <button
            type="button"
            class:on={Math.round(countdownTotal / 1000) === seconds}
            aria-pressed={Math.round(countdownTotal / 1000) === seconds}
            data-od-id={seconds === 3 ? A?.delay3 : seconds === 5 ? A?.delay5 : A?.delay10}
            onclick={() => void beginSnip(seconds * 1000, "region")}
          >{seconds} 秒</button>
        {/each}
        <button type="button" title="开始 / 重置倒计时" data-od-id={A?.delayStart} onclick={() => void beginSnip(countdownTotal, "region")}>开始倒计时</button>
      </div>
    </div>
    <div class="snip-toast top" class:show={pickToast !== "" && pickToast !== "color"} role="status" aria-live="polite" data-od-id={A?.toast}>{pickToast !== "color" ? pickToast ?? "" : ""}</div>
  </div>
{:else}
  <div class="rd rd-snip snip-free overlay-root" class:is-mock={demoView !== null} data-od-id={A?.root}>
    {#if backdropUrl && scroll?.phase !== "running"}
      <div class="snip-desk" data-od-id={A?.desk} aria-hidden="true">
        <img
          class="snip-backdrop"
          src={backdropUrl}
          alt=""
          draggable="false"
          bind:this={backdrop}
          onload={() => {
            backdropRevision += 1;
            scheduleDraw();
          }}
        />
      </div>
    {:else if isMockMode && demoView}
      <div class="snip-desk" data-od-id={A?.desk} aria-hidden="true"></div>
    {/if}
    {#if A?.veil}
      <div class="snip-veil" style="opacity:0" data-od-id={A.veil} aria-hidden="true"></div>
    {/if}
    {#if A?.paper && A?.docSheet}
      <div class="snip-paper" style="left:140px;top:180px;width:620px;height:402px;visibility:hidden" data-od-id={A.paper} aria-hidden="true">
        <div class="snip-doc-sheet" data-od-id={A.docSheet}><div class="ds-title">差旅费用报销单</div></div>
      </div>
    {/if}
    {#if A?.pinEditContent}
      <div class="pin-edit-content" style="visibility:hidden" data-od-id={A.pinEditContent} aria-hidden="true"></div>
    {/if}
    {#if A?.scrollPreview}
      <div class="scroll-preview" style="left:350px;top:96px;width:520px;height:440px;visibility:hidden" data-od-id={A.scrollPreview} aria-hidden="true"></div>
    {/if}
    <canvas
      class="stage ov-stage"
      data-od-id={A?.stage}
      bind:this={canvasEl}
      tabindex="-1"
      onpointerdown={onPointerDown}
      ondblclick={onDoubleClick}
      onpointerleave={() => {
        cursor = null;
        pendingProbePoint = null;
        clearHover();
      }}
    ></canvas>

    {#if showHover && hoverRect}
      <div
        class="ov-hot"
        data-od-id={A?.hot}
        class:is-ctl={hoverKind === "control"}
        style:left={`${hoverRect.x}px`}
        style:top={`${hoverRect.y}px`}
        style:width={`${hoverRect.w}px`}
        style:height={`${hoverRect.h}px`}
      >
        <span class="hot-tag" class:below={hoverTagBelow} data-od-id={A?.hotTag}>
          {hoverLabel}<em>{hoverKind === "control" ? "控件" : "窗口"} · {formatSize(hoverRect, scale)}</em>
        </span>
      </div>
    {:else if A?.hot}
      <div class="ov-hot" hidden data-od-id={A.hot} aria-hidden="true"><span class="hot-tag" data-od-id={A.hotTag}></span></div>
    {/if}

    {#if multiMode}
      <svg class="multi-svg" data-od-id={A?.multiSvg} viewBox={`0 0 ${viewport.w} ${viewport.h}`} preserveAspectRatio="none" aria-hidden="true">
        <path d={multiPath} />
      </svg>
      {#each multiRegions as rect, index (index)}
        <button
          type="button"
          class="multi-region is-on"
          data-od-id={index === 0 ? A?.region1 : index === 1 ? A?.region2 : index === 2 ? A?.region3 : undefined}
          aria-pressed="true"
          aria-label={`区域 ${index + 1}`}
          style:left={`${rect.x}px`}
          style:top={`${rect.y}px`}
          style:width={`${rect.w}px`}
          style:height={`${rect.h}px`}
          onclick={() => {
            multiRegions = multiRegions.filter((_, i) => i !== index);
            scheduleDraw();
          }}
        ><span class="multi-badge">{index + 1}</span></button>
      {/each}
      {#if A?.regionAdd}
        <button
          type="button"
          class="multi-region"
          data-od-id={A.regionAdd}
          aria-label="添加区域"
          style="left:600px;top:270px;width:456px;height:96px"
          onclick={() => notify("Shift+点击窗口或控件添加区域", 3000)}
        ><span class="multi-badge">+ 添加</span></button>
      {/if}
    {/if}

    <div
      class="snip-sel no-dim"
      data-od-id={A?.sel}
      hidden={!selection || scroll?.phase === "running"}
      style={selection ? `left:${selection.x}px;top:${selection.y}px;width:${selection.w}px;height:${selection.h}px` : ""}
    >
      <i class="hd nw"></i>
      <i class="hd n"></i>
      <i class="hd ne"></i>
      <i class="hd e"></i>
      <i class="hd se"></i>
      <i class="hd s"></i>
      <i class="hd sw"></i>
      <i class="hd w"></i>
      <span class="size-tag" data-od-id={A?.sizeTag} style="right:8px;top:8px;bottom:auto">{selection ? formatSize(selection, scale) : "0 × 0"}{selection && scroll ? " · 滚动区域" : ""}</span>
      {#if A?.annLayer}
        <div class="ann-layer" style="visibility:hidden" data-od-id={A.annLayer} aria-hidden="true"></div>
      {/if}
    </div>

    {#if pinEdit}
      <div class="pin-edit-chip" data-od-id={A?.pinEditChip}>贴图再标注 · 完成写回贴图</div>
    {:else if historyEdit}
      <div class="pin-edit-chip is-history">历史重新标注 · 保存为新条目</div>
    {:else if !quickActions}
      <div class="snip-hint" data-od-id={A?.hint}>
        <span data-od-id={A?.hintMain}>{hintMain}</span>
        {#each hintExtras as extra (extra)}
          <span class="sep"></span>
          <span>{extra}</span>
        {/each}
        <span class="sep"></span>
        <span class="dim" data-od-id={A?.hintDim}>{hintDim}</span>
      </div>
    {/if}

    {#if showKeyHints && !scroll && !ocr.open && !quickActions && !pinEdit && !historyEdit}
      <div class="ov-hints" data-od-id={A?.hints}>
        <div class="ov-hints-head">
          <span class="ov-hints-title">键位提示</span>
          <span class="ov-hints-sub">当前工具：<b>{toolKeyLabel(tool)}</b> · 随当前工具高亮</span>
          <span class="sp"></span>
          <kbd>F1</kbd><span>显示 / 隐藏（按 F1 显示）</span>
        </div>
        <div class="ov-hints-row" aria-label="工具键位（当前工具高亮）">
          {#each TOOLS as item (item.kind)}
            <span class="grp" class:on={tool === item.kind}><kbd>{item.key.toUpperCase()}</kbd>{item.label}</span>
          {/each}
        </div>
        <div class="ov-hints-row" aria-label="高频动作">
          <span class="grp"><kbd>↵</kbd>完成</span>
          <span class="grp"><kbd>⌘⇧C</kbd>仅复制</span>
          <span class="grp"><kbd>⌘S</kbd>保存</span>
          <span class="grp"><kbd>⌘C</kbd>复制图像</span>
          <span class="grp"><kbd>⌘O</kbd>OCR</span>
          <span class="grp"><kbd>⌘Z</kbd>撤销</span>
          <span class="grp"><kbd>⌘Y</kbd>/<kbd>⌘⇧Z</kbd>重做</span>
          <span class="grp"><kbd>⌘⌫</kbd>清空全部标注（按钮需确认）</span>
          <span class="grp"><kbd>Tab</kbd>切层</span>
          <span class="grp"><kbd>⇧Tab</kbd>上一个窗口</span>
          <span class="grp"><kbd>↑</kbd><kbd>↓</kbd><kbd>←</kbd><kbd>→</kbd>微调选区 / 选中标注 1px</span>
          <span class="grp"><kbd>⇧方向</kbd>10px</span>
          <span class="grp"><kbd>⌘L</kbd>长截图</span>
          <span class="grp"><kbd>⌘I</kbd>贴纸</span>
          <span class="grp"><kbd>⌘U</kbd>上传</span>
          <span class="grp"><kbd>⌘⇧S</kbd>另存为</span>
          <span class="grp"><kbd>滚动中</kbd><kbd>Enter</kbd>手动完成 · <kbd>Esc</kbd>取消</span>
          <span class="grp"><kbd>Esc</kbd>取消 / 分层返回</span>
        </div>
      </div>
    {/if}

    {#if !scroll && !ocr.open && !quickActions && (selection || (snipPrefs.toolbar.pinned && !pinEdit && !historyEdit))}
      <div class="tb-anchor" style={toolbarStyle} data-od-id={A?.tbAnchor}>
        <Toolbar
          {tool}
          tools={resolveToolbarTools(snipPrefs.toolbar, TOOLS)}
          color={selectedAnnotation ? selectedAnnotation.style.color : color}
          lineWidth={selectedAnnotation ? selectedAnnotation.style.lineWidth : lineWidth}
          fontSize={selectedAnnotation ? selectedAnnotation.style.fontSize : fontSize}
          {hintTier}
          {canUndo}
          {canRedo}
          {feather}
          {opacity}
          {arrowStyle}
          {smooth}
          {watermarkText}
          {anchor}
          pinEdit={pinEdit || historyEdit}
          {uploading}
          anchors={A ?? undefined}
          onTool={(kind) => {
            tool = kind;
            if (kind !== "select") selectedId = null;
          }}
          onColor={applyColor}
          onLineWidth={applyLineWidth}
          onFontSize={applyFontSize}
          onUndo={undo}
          onRedo={redo}
          onClear={clearAll}
          onCancel={() => void cancel()}
          onCommit={() => void commit()}
          onCopyOnly={!pinEdit && !historyEdit ? () => void commit(undefined, true) : undefined}
          onCycleHint={cycleHint}
          onFeather={(value) => (feather = value)}
          onOpacity={(value) => (opacity = value)}
          onArrowStyle={(next) => (arrowStyle = next)}
          onSmooth={(next) => (smooth = next)}
          onWatermarkText={(value) => (watermarkText = value)}
          onAnchor={(value) => (anchor = value)}
          onScroll={() => void startScrollCapture()}
          onOcr={() => void runOcr()}
          onUpload={() => void uploadCurrent()}
          onSticker={() => stickerInputEl?.click()}
          selected={selectedAnnotation !== null}
          onDuplicate={duplicateSelected}
          onRaise={raiseSelected}
          onLower={lowerSelected}
          onDelete={deleteSelected}
        />
      </div>
    {/if}

    {#if multiRegions.length >= 2 && !scroll && !ocr.open && !quickActions}
      <div class="multi-bar" role="status" data-od-id={A?.multiBar}>
        <span class="mc" data-od-id={A?.multiCount}>已选 {multiRegions.length} 个</span>
        <span class="mh">Shift 再点添加 / 已选再点移除 · Enter 拼合 · Esc 清空</span>
        <button type="button" class="primary" data-od-id={A?.multiMerge} disabled={busy} onclick={() => void captureMulti()}>拼合截图</button>
        <button type="button" class="ghost" data-od-id={A?.multiClear} disabled={busy} onclick={() => { multiRegions = []; clearHover(); scheduleDraw(); }}>清空</button>
      </div>
    {/if}

    {#if quickActions}
      <div class="quick-card" role="dialog" aria-label="截图快速动作" bind:this={quickCardEl} data-od-id={A?.quickCard}>
        <div class="qh" data-od-id={A?.quickHead}>
          <span class="qt">截图已保存</span>
          <span class="qp" title={quickActions.path}>{quickActions.path}</span>
        </div>
        <div class="qa" data-od-id={A?.quickActions} onfocusin={(event) => (quickFocused = (event.target as HTMLElement | null)?.closest("[data-qkind]")?.getAttribute("data-qkind") ?? null)}>
          {#each quickActionEntries(quickActions.openWith) as item (item.kind)}
            {@const busy = item.kind !== "close" && quickActionBusy === item.kind}
            <button
              type="button"
              class="qbtn"
              class:primary={item.kind === "open"}
              class:ghost={item.kind === "close"}
              class:is-focus={quickFocused === item.kind}
              data-qkind={item.kind}
              disabled={item.kind !== "close" && quickActionBusy !== null}
              onclick={() => (item.kind === "close" ? void closeQuickActions() : void runQuickAction(item.kind))}
            ><span class="qkey">{item.index}</span>{busy ? "处理中…" : item.label}</button>
          {/each}
        </div>
        {#if quickActions.error}<div class="qnotice" role="alert">失败：{quickActions.error}</div>{/if}
        <div class="qnotice" role="status" aria-live="polite" data-od-id={A?.quickNotice}>{quickActions.notice ?? ""}</div>
        <div class="qhint" data-od-id={A?.quickHint}><kbd>1</kbd>–<kbd>{quickActionEntries(quickActions.openWith).length}</kbd> 直接执行对应动作 · <kbd>Esc</kbd> 关闭 · 不会重复保存或复制</div>
      </div>
    {/if}

    {#if A?.reopen}
      <button type="button" class="snip-chip" hidden data-od-id={A.reopen} style="position:absolute;z-index:50;left:50%;bottom:22px;transform:translateX(-50%);border:0">重新演示</button>
    {/if}

    <input
      type="file"
      accept="image/png,image/jpeg"
      hidden
      bind:this={stickerInputEl}
      onchange={onStickerFile}
    />

    {#if textEdit}
      <input
        class="ov-inline-text"
        data-od-id={A?.inlineText}
        bind:this={textInputEl}
        value={textEdit.value}
        aria-label="文字标注输入"
        spellcheck="false"
        autocomplete="off"
        oninput={(event) => {
          if (textEdit) textEdit.value = (event.currentTarget as HTMLInputElement).value;
        }}
        style:left={`${textEdit.x}px`}
        style:top={`${textEdit.y}px`}
        style:color={color}
        style:font-size={`${fontSize}px`}
        style:width={`${Math.max(160, textEdit.value.length * fontSize + 24)}px`}
        onkeydown={(event) => {
          event.stopPropagation();
          if (event.key === "Enter") {
            event.preventDefault();
            submitText();
          } else if (event.key === "Escape") {
            event.preventDefault();
            textEdit = null;
          }
        }}
        onblur={submitText}
      />
    {/if}

    {#if isMockMode && cursor && !scroll}
      <svg class="snip-pointer" data-od-id={A?.pointer} viewBox="0 0 24 24" style:left={`${cursor.x}px`} style:top={`${cursor.y}px`} aria-hidden="true">
        <path d="M5 3l14 8-6.2 1.6L10 19z" fill="#101014" stroke="#ffffff" stroke-width="1.5" stroke-linejoin="round" />
      </svg>
    {/if}
    {#if showMagnifier && backdrop && cursor && !scroll}
      <Magnifier {backdrop} {cursor} {scale} {viewport} shift={shiftHeld} revision={backdropRevision} anchors={A ?? undefined} />
    {/if}

    {#if pickToast === "color" && pickColorHex}
      <div class="pick-toast" role="status" aria-live="polite" data-od-id={A?.pickToast}>
        <span class="sw" style:background={pickColorHex}></span>已复制 <code data-od-id={A?.pickCode}>{pickColorHex}</code> 到剪贴板，可直接粘贴
        <button type="button" class="x" aria-label="关闭提示" data-od-id={A?.pickX} onclick={finishPickToast}>×</button>
      </div>
    {/if}
    <div class="snip-toast top" class:show={pickToast !== "" && pickToast !== "color"} role="status" aria-live="polite" data-od-id={A?.toast}>{pickToast !== "color" ? pickToast ?? "" : ""}</div>

    {#if ocr.open && ocr.phase === "running" && !ocr.result}
      <div class="flow-card" role="status" data-od-id={A?.flowCard}>
        <div class="flow-head" data-od-id={A?.flowHead}>
          <span class="dot"></span><span>识别文字</span><span class="local">本地 Vision</span>
        </div>
        <div data-od-id={A?.stateRunning}>
          <div class="flow-running"><span class="ocr-spinner"></span><span>正在识别选区…</span></div>
          <div class="flow-text">本地 Vision 在设备端识别，图片不会上传。</div>
        </div>
        <div hidden data-od-id={A?.stateDone}></div>
        <div hidden data-od-id={A?.stateContinuous}></div>
        <div hidden data-od-id={A?.stateFail}></div>
      </div>
    {:else if ocr.open}
      <OcrPanel
        {ocr}
        applied={ocrApplied}
        anchors={A ?? undefined}
        onCopyAll={() => void copyOcrAll()}
        onCopyBlock={(text) => void copyOcrBlock(text)}
        onCopyText={(text) => void copyOcrBlock(text)}
        onPin={() => void pinOcrResult()}
        onEdit={returnToAnnotation}
        onApplyMosaic={applyPrivacyMosaic}
        onClose={closeOcrPanel}
        onSetOptions={setOcrOptions}
        onToggleContinuous={toggleOcrContinuous}
        onReselect={reselectOcr}
      />
    {/if}

    {#if scroll}
      <div class="scroll-card" data-od-id={A?.scrollCard} style={`${scrollCardStyle};bottom:auto;transform:none;`} role="status">
        <div hidden={scroll.phase !== "running"} data-od-id={A?.scrollStateRunning}>
          <div class="scroll-status running">
            <span class="scroll-dot"></span>
            <span class="scroll-title">滚动截图进行中…</span>
            <span class="scroll-meta">{scrollModeLabel(scroll.mode)}</span>
            <span class="scroll-meta">已拼 {scroll.stitchedHeight === null ? "—" : `${scroll.stitchedHeight} px`}</span>
            <span class="scroll-mode-seg" role="group" aria-label="滚动模式">
              {#each [["auto", "自动"], ["manual", "手动"], ["up", "向上"]] as [mode, label] (mode)}
                <button
                  type="button"
                  class:on={scroll.mode === mode}
                  aria-pressed={scroll.mode === mode}
                  onclick={() => notify(`滚动模式：${label}（由启动方式决定）`, 3000)}
                >{label}</button>
              {/each}
            </span>
          </div>
          {#if scroll.mode === "manual"}
            <div class="scroll-line">请滚动页面，定时抓帧并拼接</div>
          {:else}
            <div class="scroll-line">正在逐段抓取并拼接 · Enter 手动完成 · Esc 取消</div>
          {/if}
          <div class="scroll-line dim">已抓段自动拼接为长图</div>
          <div class="scroll-actions">
            <button type="button" onclick={() => void stopScroll()}>取消（Esc）</button>
            <button type="button" class="primary" onclick={() => void finishScroll()}>手动完成（Enter）</button>
          </div>
        </div>
        <div hidden={scroll.phase === "running"} data-od-id={A?.scrollStateDone}>
          <div class={`scroll-status ${scroll.status === "success" ? "success" : "running"}`}>
            <span class="scroll-dot"></span>
            <span class="scroll-title">{scrollStatusLabel(scroll.status)}</span>
            <span class="scroll-meta">{scrollModeLabel(scroll.mode)}</span>
            <span class="scroll-meta">已拼 {scroll.stitchedHeight === null ? "—" : `${scroll.stitchedHeight} px`}</span>
          </div>
          <div class="scroll-line strong">已拼接 {scroll.segments} 段 · {scroll.pixelW}×{scroll.pixelH} 像素</div>
          <div class="scroll-line dim">高度 {Math.round(scroll.heightPt)} pt · 已落盘并复制</div>
          <div class="scroll-line">{scroll.message}</div>
          {#if scroll.path}<div class="scroll-path" title={scroll.path}>{scroll.path}</div>{/if}
          <div class="scroll-actions">
            <button type="button" onclick={dismissScroll}>关闭提示</button>
            <button type="button" class="primary" onclick={() => void cancel()}>结束</button>
          </div>
        </div>
      </div>
    {/if}

    {#if autotest}
      <div style="position:absolute;left:8px;bottom:8px;z-index:90;padding:4px 8px;border-radius:6px;background:rgba(0,0,0,.6);color:#fff;font-size:11px">autotest · {lastUndo} · 标注 {annotations.length} 条</div>
    {/if}
  </div>
{/if}
