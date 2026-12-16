<script lang="ts">
  import { onMount, tick } from "svelte";
  import {
    cancelSnip,
    commitSnip,
    copyOverlayText,
    fetchBackdrop,
    scrollCapture,
    scrollStop,
  } from "./api";
  import { flattenSelection, isDegenerate } from "./annotations";
  import { runAutotest as runAutotestDrive } from "./autotest";
  import { record, redo as redoHistory, takeSnapshot, undo as undoHistory, type Snapshot } from "./history";
  import { resolveKey } from "./keys";
  import { clampRect, dragRect, hitHandle, nextNumber, resizeRect, translateRect } from "./geometry";
  import { formatHex } from "./magnifier";
  import { sampleBackdropColor } from "./sampling";
  import {
    DEFAULT_WATERMARK,
    nextHintTier,
    readHintTier,
    toolLabel,
    writeHintTier,
  } from "./tools";
  import { cycleWindow, hitWindow, selectionForWindow } from "./windows";
  import { renderScene } from "./render";
  import type {
    Annotation,
    Handle,
    Point,
    Rect,
    ToolKind,
    WatermarkAnchor,
    WindowView,
  } from "./types";
  import Magnifier from "./Magnifier.svelte";
  import Toolbar from "./Toolbar.svelte";
  import "./overlay.css";

  interface Props {
    sessionId: string;
    displayId: number;
    /** 抓屏像素 ÷ 屏幕点：尺寸标签与压平导出都用它。 */
    scale: number;
  }

  let { sessionId, displayId, scale }: Props = $props();

  const params = new URLSearchParams(location.search);
  const autotest = params.get("autotest");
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

  let windows = $state<WindowView[]>([]);
  let selection = $state<Rect | null>(null);
  let annotations = $state<Annotation[]>([]);
  /** 撤销快照：标注 + 选区（裁剪改的是选区，必须一起回滚）；纯逻辑在 history.ts。 */
  let undoStack = $state<Snapshot[]>([]);
  let redoStack = $state<Snapshot[]>([]);
  /** 滚动截图卡片与状态（running 期间覆盖层内容必须清空）。 */
  interface ScrollCard {
    phase: "running" | "done";
    segments: number;
    heightPt: number;
    pixelW: number;
    pixelH: number;
    path: string;
    reason: string;
    message: string;
  }
  let scroll = $state<ScrollCard | null>(null);
  let tool = $state<ToolKind | null>(null);
  let color = $state("#FF3B30");
  let lineWidth = $state(4);
  let fontSize = $state(18);
  /** 聚光灯羽化（点）。 */
  let feather = $state(24);
  /** 水印透明度与文字、九宫格位置。 */
  let opacity = $state(0.3);
  let watermarkText = $state(DEFAULT_WATERMARK);
  let anchor = $state<WatermarkAnchor>("bottomRight");
  let hintTier = $state(0);
  let textEdit = $state<{ x: number; y: number; value: string } | null>(null);
  let textInputEl: HTMLInputElement | undefined = $state();
  let cursor = $state<Point | null>(null);
  let shiftHeld = $state(false);
  let hoverWindow = $state<WindowView | null>(null);
  let hoverRect = $state<Rect | null>(null);
  let windowIndex = $state<number | null>(null);
  let pickToast = $state<string | null>(null);
  let copyPath = $state("");
  let clickCandidate: Rect | null = null;

  type DragMode = "create" | "move" | "resize" | "draw";
  interface DragState {
    mode: DragMode;
    anchor: Point;
    handle?: Handle;
    origin?: Rect;
    annotation?: Annotation;
  }
  let drag: DragState | null = null;
  let serial = 1;
  let frame = 0;

  const canUndo = $derived(undoStack.length > 0);
  const canRedo = $derived(redoStack.length > 0);
  const showMagnifier = $derived(
    !isCountdown && !!backdrop && !!cursor && !busy && !textEdit && (tool === "pick" || !selection),
  );
  const hoverLabel = $derived(
    hoverWindow ? hoverWindow.owner || hoverWindow.title || (hoverWindow.dock ? "Dock" : "窗口") : "",
  );

  const toolbarStyle = $derived.by(() => {
    const selected = selection;
    if (!selected) return "display:none";
    // 14 个工具 + 选项行后工具条更宽更高：按行数估高，避免贴边被裁或钻到 Dock 下。
    const optionRows = tool === "watermark" ? 3 : tool === "spotlight" || tool === "crop" ? 1 : 0;
    const height = 96 + optionRows * 26;
    const half = 300;
    const left = Math.min(Math.max(selected.x + selected.w / 2, half), viewport.w - half);
    const below = selected.y + selected.h + 10;
    const above = below + height > viewport.h - 8;
    // 整屏 / 贴顶选区：工具条放屏内顶部居中（底部会被 Dock 窗口盖住）。
    if (above && selected.y < height + 40) {
      return `left:${viewport.w / 2}px;top:32px;transform:translate(-50%, 0);`;
    }
    const top = above ? selected.y - 10 : below;
    return `left:${left}px;top:${top}px;transform:translate(-50%, ${above ? "-100%" : "0"});`;
  });

  onMount(() => {
    hintTier = readHintTier();
    updateViewport();
    if (isCountdown) {
      startCountdown();
    } else {
      void loadBackdrop();
      if (autotest) void runAutotest();
    }
    const focus = () => canvasEl?.focus();
    focus();
    const onKeyUp = (event: KeyboardEvent) => {
      if (event.key === "Shift") shiftHeld = false;
    };
    window.addEventListener("focus", focus);
    window.addEventListener("keyup", onKeyUp);
    return () => {
      window.removeEventListener("focus", focus);
      window.removeEventListener("keyup", onKeyUp);
      if (countdownTimer) window.clearInterval(countdownTimer);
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
    void scroll;
    scheduleDraw();
  });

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
      hover: hoverRect,
      hoverLabel,
    });
  }

  function pointOf(event: PointerEvent): Point {
    const bounds = canvasEl?.getBoundingClientRect();
    const left = bounds?.left ?? 0;
    const top = bounds?.top ?? 0;
    return { x: event.clientX - left, y: event.clientY - top };
  }

  /** 无选区时悬停窗口：高亮描边 + 尺寸标签。 */
  function updateHover(point: Point) {
    if (selection) {
      hoverWindow = null;
      hoverRect = null;
      return;
    }
    const hit = hitWindow(windows, point, viewport);
    hoverWindow = hit;
    hoverRect = selectionForWindow(hit, point, viewport);
  }

  function onPointerDown(event: PointerEvent) {
    if (event.button !== 0 || busy || isCountdown) return;
    const point = pointOf(event);
    if (tool === "pick") {
      void pickColor(point);
      return;
    }
    const selected = selection;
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
    const candidate = hitWindow(windows, point, viewport);
    clickCandidate = selectionForWindow(candidate, point, viewport);
    hoverWindow = candidate;
    hoverRect = clickCandidate;
    selection = null;
    drag = { mode: "create", anchor: point };
  }

  function onPointerMove(event: PointerEvent) {
    if (isCountdown) return;
    const point = pointOf(event);
    cursor = point;
    shiftHeld = event.shiftKey;
    if (!drag) {
      if (!busy) updateHover(point);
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
      if (annotation.kind === "freehand" || annotation.kind === "highlight") {
        annotation.points = [...annotation.points, point];
      }
      annotation.end = point;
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
        hoverWindow = null;
        hoverRect = null;
      } else if (selection && (selection.w < 1 || selection.h < 1)) {
        selection = null;
      }
    }
    if (current.mode === "draw" && current.annotation && !isDegenerate(current.annotation)) {
      pushHistory();
      annotations = [...annotations, current.annotation];
      bumpHint();
    }
    clickCandidate = null;
    scheduleDraw();
  }

  function makeAnnotation(kind: ToolKind, start: Point): Annotation {
    return {
      id: serial++,
      kind,
      start,
      end: start,
      points: kind === "freehand" || kind === "highlight" ? [start] : [],
      text: "",
      rotation: 0,
      style: {
        color,
        lineWidth,
        filled: false,
        dashed: false,
        fontSize,
        bold: false,
        block: 14,
        blurRadius: 14,
        feather,
        opacity,
      },
      z: annotations.reduce((max, item) => Math.max(max, item.z), 0) + 1,
    };
  }

  async function openText(point: Point) {
    textEdit = { x: point.x, y: point.y, value: "" };
    await tick();
    textInputEl?.focus();
  }

  function submitText() {
    const edit = textEdit;
    textEdit = null;
    if (!edit || edit.value.trim().length === 0) return;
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
  }

  function redo() {
    const step = redoHistory(undoStack, redoStack, snapshot());
    if (!step) return;
    undoStack = step.undoStack;
    redoStack = step.redoStack;
    annotations = step.current.annotations;
    selection = step.current.selection;
  }

  function clearAll() {
    if (annotations.length === 0) return;
    pushHistory();
    annotations = [];
  }

  function removeLast() {
    if (annotations.length === 0) return;
    pushHistory();
    annotations = annotations.slice(0, -1);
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

  function fullScreenRect(): Rect {
    return { x: 0, y: 0, w: viewport.w, h: viewport.h };
  }

  /** Tab：按前后序在窗口间循环，直接选中该窗口 frame（Dock 取贴边带）。 */
  function cycleToWindow(step: number) {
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
    hoverWindow = null;
    hoverRect = null;
    pickToast = `窗口 ${index + 1}/${windows.length} · ${target.owner || target.title || "窗口"}`;
    window.setTimeout(() => (pickToast = null), 1800);
  }

  async function pickColor(point: Point) {
    const sampled = sampleBackdropColor(backdrop, point, scale);
    if (!sampled) return;
    const hex = formatHex(sampled.r, sampled.g, sampled.b);
    color = hex;
    await copyText(hex);
    pickToast = `已取色 ${hex} · 已复制（${copyPath}）`;
    window.setTimeout(() => (pickToast = null), 12000);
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
    if (textEdit || isCountdown) return;
    if (event.key === "Shift") shiftHeld = true;
    // 滚动截图期间只响应停止 / 关闭，避免误触改选区或提交。
    if (scroll) {
      const closing = event.key === "Escape" || (scroll.phase === "done" && event.key === "Enter");
      if (closing) {
        event.preventDefault();
        if (scroll.phase === "running") void stopScroll();
        else void cancel();
      }
      return;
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
      case "delete":
        removeLast();
        break;
      case "cancel":
        void cancel();
        break;
      case "commit":
        void commit();
        break;
      case "move":
        tool = null;
        break;
      case "selectAll":
        selection = fullScreenRect();
        hoverWindow = null;
        hoverRect = null;
        break;
      case "fullScreen":
        selection = fullScreenRect();
        hoverWindow = null;
        hoverRect = null;
        void commit(fullScreenRect());
        break;
      case "windowCycle":
        cycleToWindow(event.shiftKey ? -1 : 1);
        break;
      case "tool":
        tool = action.tool;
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
    if (!selected || busy || scroll) return;
    busy = true;
    scroll = {
      phase: "running",
      segments: 0,
      heightPt: 0,
      pixelW: 0,
      pixelH: 0,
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
        segments: result.segments,
        heightPt: result.heightPt,
        pixelW: result.pixelW,
        pixelH: result.pixelH,
        path: result.path,
        reason: result.reason,
        message: result.message,
      };
    } catch (error) {
      console.error("滚动截图失败", error);
      scroll = {
        phase: "done",
        segments: 0,
        heightPt: 0,
        pixelW: 0,
        pixelH: 0,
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

  function dismissScroll() {
    scroll = null;
  }

  /** 抓取期间的进度卡片：落在选区里就会被截进去，所以与选区相交时直接不显示。 */
  const scrollCardStyle = $derived.by(() => {
    const cardWidth = 330;
    const cardHeight = 96;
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

  async function cancel() {
    try {
      await cancelSnip(sessionId);
    } catch (error) {
      console.error("取消截图失败", error);
    }
  }

  async function commit(rectOverride?: Rect) {
    const selected = rectOverride ?? selection;
    if (!selected || busy) return;
    busy = true;
    try {
      const payload = flattenSelection(backdrop, selected, annotations, scale);
      await commitSnip({
        sessionId,
        displayId,
        rect: selected,
        annotations,
        cropPngBase64: payload,
      });
    } catch (error) {
      console.error("确认截图失败", error);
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

{#if isCountdown}
  <div class="snip-overlay overlay countdown">
    <div class="countdown-card">
      <div class="countdown-number">{Math.max(1, Math.ceil(countdownLeft / 1000))}</div>
      <div class="countdown-copy">延时截图 · 现在可以打开菜单 / 悬浮层</div>
      <div class="countdown-hint">倒计时结束后自动抓屏</div>
    </div>
  </div>
{:else}
  <div class="snip-overlay overlay">
    {#if backdropUrl && scroll?.phase !== "running"}
      <img
        class="backdrop"
        src={backdropUrl}
        alt=""
        draggable="false"
        bind:this={backdrop}
        onload={() => {
          backdropRevision += 1;
          scheduleDraw();
        }}
      />
    {/if}
    <canvas
      class="stage"
      bind:this={canvasEl}
      tabindex="-1"
      onpointerdown={onPointerDown}
      onpointerleave={() => {
        cursor = null;
        hoverWindow = null;
        hoverRect = null;
      }}
    ></canvas>

    {#if !selection && !scroll}
      <div class="hint">
        {#if loadError}
          <span class="error">背景图加载失败：{loadError}</span>
        {:else if !backdrop}
          <span>正在准备截图…</span>
        {:else}
          <span>拖拽框选 · 单击选窗口 · Tab 循环</span>
          <span class="dim">⌘A 全选 · ⌘F 全屏 · Esc 取消</span>
        {/if}
      </div>
    {/if}

    {#if selection && !scroll}
      <div class="toolbar-anchor" style={toolbarStyle}>
        <Toolbar
          {tool}
          {color}
          {lineWidth}
          {fontSize}
          {hintTier}
          {canUndo}
          {canRedo}
          {feather}
          {opacity}
          {watermarkText}
          {anchor}
          onTool={(kind) => (tool = kind)}
          onColor={(next) => (color = next)}
          onLineWidth={(next) => (lineWidth = next)}
          onFontSize={(next) => (fontSize = next)}
          onUndo={undo}
          onRedo={redo}
          onClear={clearAll}
          onCancel={() => void cancel()}
          onCommit={() => void commit()}
          onCycleHint={cycleHint}
          onFeather={(value) => (feather = value)}
          onOpacity={(value) => (opacity = value)}
          onWatermarkText={(value) => (watermarkText = value)}
          onAnchor={(value) => (anchor = value)}
          onScroll={() => void startScrollCapture()}
        />
      </div>
    {/if}

    {#if textEdit}
      <input
        class="text-input"
        bind:this={textInputEl}
        bind:value={textEdit.value}
        style:left={`${textEdit.x}px`}
        style:top={`${textEdit.y}px`}
        style:color={color}
        style:font-size={`${fontSize}px`}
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

    {#if selection && tool && tool !== "pick" && !scroll}
      <div class="tool-chip">{toolLabel(tool)}</div>
    {/if}

    {#if showMagnifier && backdrop && cursor && !scroll}
      <Magnifier {backdrop} {cursor} {scale} {viewport} shift={shiftHeld} revision={backdropRevision} />
    {/if}

    {#if pickToast && !scroll}
      <div class="pick-toast">{pickToast}</div>
    {/if}

    {#if scroll}
      <div class="scroll-card" style={scrollCardStyle} role="status">
        {#if scroll.phase === "running"}
          <div class="scroll-title">滚动截图进行中…</div>
          <div class="scroll-line">正在逐段抓取并拼接 · Esc 停止并保留已抓段</div>
        {:else}
          <div class="scroll-title">长截图完成</div>
          <div class="scroll-line strong">已拼接 {scroll.segments} 段 · 高度 {Math.round(scroll.heightPt)} px</div>
          <div class="scroll-line dim">{scroll.pixelW} × {scroll.pixelH} 像素 · 已落盘并复制</div>
          <div class="scroll-line">{scroll.message}</div>
          {#if scroll.path}<div class="scroll-path">{scroll.path}</div>{/if}
          <div class="scroll-actions">
            <button type="button" class="scroll-btn" onclick={dismissScroll}>关闭提示</button>
            <button type="button" class="scroll-btn primary" onclick={() => void cancel()}>结束</button>
          </div>
        {/if}
      </div>
    {/if}

    {#if autotest}
      <div class="autotest-badge">autotest · {lastUndo} · 标注 {annotations.length} 条</div>
    {/if}
  </div>
{/if}
