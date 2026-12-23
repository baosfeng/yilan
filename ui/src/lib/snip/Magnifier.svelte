<script lang="ts">
  /** 放大镜：120pt 方块 / 8× / 15×15 像素格；样式与 DOM 沿用原型 .snip-mag。 */
  import {
    MAGNIFIER_SIZE,
    formatHex,
    formatRgb,
    planMagnifier,
  } from "./magnifier";
  import { sampleBackdropColor } from "./sampling";
  import type { Point } from "./types";

  interface Props {
    backdrop: HTMLImageElement;
    cursor: Point;
    scale: number;
    viewport: { w: number; h: number };
    shift: boolean;
    /** 底图解码完成计数（img.onload 后加一，触发重绘）。 */
    revision: number;
    /** dev mock 原型 parity 锚点。 */
    anchors?: Record<string, string>;
  }

  let { backdrop, cursor, scale, viewport, shift, revision, anchors }: Props = $props();

  let canvasEl: HTMLCanvasElement | undefined = $state();

  const plan = $derived(planMagnifier(cursor, viewport));
  const sampled = $derived(sampleBackdropColor(backdrop, cursor, scale));
  const coordinate = $derived(`X ${Math.round(cursor.x)} Y ${Math.round(cursor.y)}`);
  const colorText = $derived.by(() => {
    if (!sampled) return "—";
    return shift ? formatRgb(sampled.r, sampled.g, sampled.b) : formatHex(sampled.r, sampled.g, sampled.b);
  });
  const fmtHint = $derived(shift ? "RGB · 松开 Shift 切回 HEX" : "HEX · 按住 Shift 切换");

  function draw(): void {
    const canvas = canvasEl;
    const image = backdrop;
    if (!canvas || !image || image.naturalWidth === 0) return;
    const dpr = window.devicePixelRatio || 1;
    const side = Math.round(MAGNIFIER_SIZE * dpr);
    if (canvas.width !== side || canvas.height !== side) {
      canvas.width = side;
      canvas.height = side;
    }
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, MAGNIFIER_SIZE, MAGNIFIER_SIZE);
    ctx.imageSmoothingEnabled = false;
    ctx.drawImage(
      image,
      plan.source.x * scale,
      plan.source.y * scale,
      plan.source.w * scale,
      plan.source.h * scale,
      0,
      0,
      MAGNIFIER_SIZE,
      MAGNIFIER_SIZE,
    );
  }

  $effect(() => {
    void plan;
    void scale;
    void revision;
    draw();
  });
</script>

<div
  class="snip-mag"
  data-od-id={anchors?.mag}
  class:above={plan.readoutAbove}
  style:left={`${plan.dest.x}px`}
  style:top={`${plan.dest.y}px`}
>
  <div class="mag-lens" data-od-id={anchors?.magLens}>
    <canvas class="mag-canvas" bind:this={canvasEl} aria-hidden="true"></canvas>
    <div class="mag-grid"></div>
    <div class="mag-cross-h"></div>
    <div class="mag-cross-v"></div>
    <div class="mag-pix"></div>
  </div>
  <div class="mag-read" data-od-id={anchors?.magRead}>
    <div class="mag-line">
      <span class="mag-coord">{coordinate}</span>
      <span class="mag-sw" style:background={sampled ? `rgb(${sampled.r}, ${sampled.g}, ${sampled.b})` : "transparent"}></span>
    </div>
    <div class="mag-line"><span class="mag-val">{colorText}</span></div>
    <div class="mag-line"><span class="mag-fmt">{fmtHint}</span></div>
  </div>
</div>
