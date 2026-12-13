<script lang="ts">
  import { onMount, tick } from "svelte";
  import { cancelSnip, commitSnip, fetchBackdrop } from "./api";
  import { flattenSelection, isDegenerate } from "./annotations";
  import { demoAnnotations, demoRect, sleep, waitFor } from "./autotest";
  import { resolveKey } from "./keys";
  import {
    clampRect,
    dragRect,
    hitHandle,
    nextNumber,
    resizeRect,
    translateRect,
  } from "./geometry";
  import { readHintTier, writeHintTier, nextHintTier, toolLabel } from "./tools";
  import { renderScene } from "./render";
  import type { Annotation, Handle, Point, Rect, ToolKind } from "./types";
  import Toolbar from "./Toolbar.svelte";
  import "./overlay.css";

  interface Props {
    sessionId: string;
    displayId: number;
    /** 抓屏像素 ÷ 屏幕点：尺寸标签与压平导出都用它。 */
    scale: number;
  }

  let { sessionId, displayId, scale }: Props = $props();

  let viewport = $state({ w: window.innerWidth, h: window.innerHeight });
  let canvasEl: HTMLCanvasElement | undefined = $state();
  let backdrop = $state<HTMLImageElement | null>(null);
  let backdropUrl = $state<string | null>(null);
  let loadError = $state<string | null>(null);
  let busy = $state(false);
  const autotest = new URLSearchParams(location.search).get("autotest") === "1";
  let lastUndo = $state("");

  let selection = $state<Rect | null>(null);
  let annotations = $state<Annotation[]>([]);
  let undoStack = $state<Annotation[][]>([]);
  let redoStack = $state<Annotation[][]>([]);
  let tool = $state<ToolKind | null>(null);
  let color = $state("#FF3B30");
  let lineWidth = $state(4);
  let fontSize = $state(18);
  let hintTier = $state(0);
  let textEdit = $state<{ x: number; y: number; value: string } | null>(null);
  let textInputEl: HTMLInputElement | undefined = $state();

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

  const toolbarStyle = $derived.by(() => {
    const selected = selection;
    if (!selected) return "display:none";
    const half = 230;
    const below = selected.y + selected.h + 10;
    const above = below + 78 > viewport.h - 8;
    const top = above ? selected.y - 10 : below;
    const left = Math.min(Math.max(selected.x + selected.w / 2, half), viewport.w - half);
    return `left:${left}px;top:${top}px;transform:translate(-50%, ${above ? "-100%" : "0"});`;
  });

  onMount(() => {
    hintTier = readHintTier();
    updateViewport();
    void loadBackdrop();
    if (autotest) void runAutotest();
    const focus = () => canvasEl?.focus();
    focus();
    window.addEventListener("focus", focus);
    return () => window.removeEventListener("focus", focus);
  });

  $effect(() => {
    void selection;
    void annotations;
    void viewport;
    void backdrop;
    scheduleDraw();
  });

  async function loadBackdrop() {
    try {
      backdropUrl = await fetchBackdrop(sessionId, displayId);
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
    renderScene(ctx, {
      dpr,
      width: viewport.w,
      height: viewport.h,
      selection,
      annotations,
      draft: drag?.annotation ?? null,
      backdrop,
      scale,
    });
  }

  function pointOf(event: PointerEvent): Point {
    const bounds = canvasEl?.getBoundingClientRect();
    const left = bounds?.left ?? 0;
    const top = bounds?.top ?? 0;
    return { x: event.clientX - left, y: event.clientY - top };
  }

  function onPointerDown(event: PointerEvent) {
    if (event.button !== 0 || busy) return;
    const point = pointOf(event);
    const selected = selection;
    if (selected) {
      const handle = hitHandle(selected, point, 8);
      if (handle) {
        drag = { mode: "resize", anchor: point, handle, origin: { ...selected } };
        return;
      }
      const inside =
        point.x >= selected.x &&
        point.x <= selected.x + selected.w &&
        point.y >= selected.y &&
        point.y <= selected.y + selected.h;
      if (inside) {
        if (tool === null) {
          drag = { mode: "move", anchor: point, origin: { ...selected } };
        } else if (tool === "text") {
          void openText(point);
        } else if (tool === "number") {
          addNumber(point);
        } else {
          drag = { mode: "draw", anchor: point, annotation: makeAnnotation(tool, point) };
        }
        return;
      }
    }
    selection = null;
    drag = { mode: "create", anchor: point };
  }

  function onPointerMove(event: PointerEvent) {
    if (!drag || busy) return;
    const point = pointOf(event);
    if (drag.mode === "create") {
      selection = dragRect(drag.anchor, point);
    } else if (drag.mode === "move" && drag.origin) {
      const dx = point.x - drag.anchor.x;
      const dy = point.y - drag.anchor.y;
      selection = clampRect(translateRect(drag.origin, dx, dy), viewport.w, viewport.h);
    } else if (drag.mode === "resize" && drag.origin && drag.handle) {
      selection = clampRect(
        resizeRect(drag.origin, drag.handle, point),
        viewport.w,
        viewport.h,
      );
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
      if (selection && (selection.w < 1 || selection.h < 1)) selection = null;
    }
    if (current.mode === "draw" && current.annotation) {
      const annotation = current.annotation;
      if (!isDegenerate(annotation)) {
        pushHistory();
        annotations = [...annotations, annotation];
        bumpHint();
      }
    }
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

  function snapshot(): Annotation[] {
    // 手写深拷贝：$state 代理对象不走 structuredClone（个别引擎会抛 DataCloneError）。
    return annotations.map((item) => ({
      ...item,
      start: { ...item.start },
      end: { ...item.end },
      points: item.points.map((point) => ({ ...point })),
      style: { ...item.style },
    }));
  }

  function pushHistory() {
    undoStack.push(snapshot());
    if (undoStack.length > 100) undoStack.shift();
    redoStack = [];
  }

  function undo() {
    const previous = undoStack.pop();
    if (!previous) return;
    redoStack.push(snapshot());
    annotations = previous;
  }

  function redo() {
    const next = redoStack.pop();
    if (!next) return;
    undoStack.push(snapshot());
    annotations = next;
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

  /**
   * 真机演示（YILAN_SNIP_AUTOTEST=1）：自己摆选区、画 6 条标注，
   * 用真实键盘事件处理器撤销/重做，最后走确认链路；不依赖全局键盘焦点。
   */
  async function runAutotest() {
    try {
    await waitFor(() => backdrop !== null, 3000);
    const rect = demoRect();
    selection = rect;
    await sleep(1400);
    // 逐条追加并记历史，与用户真实拖拽走同一条路径（⌘Z 才有的可撤）。
    annotations = [];
    for (const item of demoAnnotations(rect, () => serial++)) {
      pushHistory();
      annotations = [...annotations, item];
    }
    await sleep(2400);
    const before = annotations.length;
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "z", metaKey: true }));
    await sleep(1600);
    lastUndo = `${before} → ${annotations.length}`;
    await sleep(1200);
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "y", metaKey: true }));
    await sleep(1600);
    await commit();
    } catch (error) {
      lastUndo = `ERR ${String(error)}`;
      console.error("[autotest] 失败", error);
    }
  }

  function onKeyDown(event: KeyboardEvent) {
    if (textEdit) return;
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
      case "tool":
        tool = action.tool;
        break;
    }
  }

  async function cancel() {
    try {
      await cancelSnip(sessionId);
    } catch (error) {
      console.error("取消截图失败", error);
    }
  }

  async function commit() {
    const selected = selection;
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

<div class="overlay">
  {#if backdropUrl}
    <img
      class="backdrop"
      src={backdropUrl}
      alt=""
      draggable="false"
      bind:this={backdrop}
      onload={scheduleDraw}
    />
  {/if}
  <canvas class="stage" bind:this={canvasEl} tabindex="-1" onpointerdown={onPointerDown}></canvas>

  {#if !selection}
    <div class="hint">
      {#if loadError}
        <span class="error">背景图加载失败：{loadError}</span>
      {:else if !backdrop}
        <span>正在准备截图…</span>
      {:else}
        <span>拖拽框选区域</span>
        <span class="dim">Esc 取消 · 回车确认</span>
      {/if}
    </div>
  {/if}

  {#if selection}
    <div class="toolbar-anchor" style={toolbarStyle}>
      <Toolbar
        {tool}
        {color}
        {lineWidth}
        {fontSize}
        {hintTier}
        {canUndo}
        {canRedo}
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

  {#if selection && tool}
    <div class="tool-chip">{toolLabel(tool)}</div>
  {/if}

  {#if autotest}
    <div class="autotest-badge">autotest · 标注 {annotations.length} 条 · ⌘Z {lastUndo}</div>
  {/if}
</div>
