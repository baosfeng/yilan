<script lang="ts">
  /** 放大镜：120pt 方块 / 8×，从已抓取底图采样（不实时截屏），Shift 切 rgb()。 */
  import {
    MAGNIFIER_SIZE,
    MAGNIFIER_ZOOM,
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
  }

  let { backdrop, cursor, scale, viewport, shift, revision }: Props = $props();

  let canvasEl: HTMLCanvasElement | undefined = $state();

  const plan = $derived(planMagnifier(cursor, viewport));
  const sampled = $derived(sampleBackdropColor(backdrop, cursor, scale));
  const coordinate = $derived(`${Math.round(cursor.x)}, ${Math.round(cursor.y)}`);
  const colorText = $derived.by(() => {
    if (!sampled) return "—";
    return shift ? formatRgb(sampled.r, sampled.g, sampled.b) : formatHex(sampled.r, sampled.g, sampled.b);
  });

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
    // 像素网格：每个底图像素一格，取色时能看清落点。
    const step = MAGNIFIER_SIZE / MAGNIFIER_ZOOM;
    ctx.strokeStyle = "rgba(255, 255, 255, 0.16)";
    ctx.lineWidth = 0.5;
    for (let index = 1; index < MAGNIFIER_ZOOM; index += 1) {
      const offset = index * step;
      ctx.beginPath();
      ctx.moveTo(offset, 0);
      ctx.lineTo(offset, MAGNIFIER_SIZE);
      ctx.stroke();
      ctx.beginPath();
      ctx.moveTo(0, offset);
      ctx.lineTo(MAGNIFIER_SIZE, offset);
      ctx.stroke();
    }
    // 十字 + 当前像素框
    ctx.strokeStyle = "rgba(255, 255, 255, 0.82)";
    ctx.lineWidth = 1;
    ctx.beginPath();
    ctx.moveTo(plan.crosshair.x, 0);
    ctx.lineTo(plan.crosshair.x, MAGNIFIER_SIZE);
    ctx.moveTo(0, plan.crosshair.y);
    ctx.lineTo(MAGNIFIER_SIZE, plan.crosshair.y);
    ctx.stroke();
    ctx.strokeStyle = "#0A84FF";
    ctx.lineWidth = 1.5;
    ctx.strokeRect(plan.crosshair.x - step / 2, plan.crosshair.y - step / 2, step, step);
  }

  $effect(() => {
    void plan;
    void scale;
    void revision;
    draw();
  });
</script>

<div
  class="magnifier"
  class:above={plan.readoutAbove}
  style:left={`${plan.dest.x}px`}
  style:top={`${plan.dest.y}px`}
>
  <canvas class="lens" bind:this={canvasEl} style:width={`${MAGNIFIER_SIZE}px`} style:height={`${MAGNIFIER_SIZE}px`}></canvas>
  <div class="readout" style:top={plan.readoutAbove ? undefined : `${MAGNIFIER_SIZE + 4}px`} style:bottom={plan.readoutAbove ? `${MAGNIFIER_SIZE + 4}px` : undefined}>
    <div class="line">
      <span class="coord">{coordinate}</span>
      <span class="swatch" style:background={sampled ? `rgb(${sampled.r}, ${sampled.g}, ${sampled.b})` : "transparent"}></span>
    </div>
    <div class="line">
      <span class="value">{colorText}</span>
      <span class="switch">⇧ {shift ? "Hex" : "RGB"}</span>
    </div>
  </div>
</div>

<style>
  .magnifier {
    position: absolute;
    z-index: 5;
    pointer-events: none;
    width: 120px;
  }

  .lens {
    display: block;
    border-radius: 8px;
    border: 1px solid rgba(255, 255, 255, 0.72);
    box-shadow: 0 10px 30px rgba(0, 0, 0, 0.42);
    background: #101014;
  }

  .readout {
    position: absolute;
    left: 0;
    width: 120px;
    box-sizing: border-box;
    padding: 5px 7px 6px;
    border-radius: 7px;
    background: rgba(20, 20, 24, 0.94);
    border: 1px solid rgba(255, 255, 255, 0.14);
    box-shadow: 0 8px 22px rgba(0, 0, 0, 0.35);
    color: #f5f5f7;
    font: 11px/1.45 "SF Mono", ui-monospace, Menlo, monospace;
  }

  .line {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 4px;
  }

  .coord { color: rgba(245, 245, 247, 0.82); white-space: nowrap; }
  .value { font-weight: 600; letter-spacing: 0.2px; white-space: nowrap; }
  /* 类名不用 .hint：overlay.css 的全局 .hint 会把它撑成顶部提示气泡（已踩过）。 */
  .switch {
    color: rgba(245, 245, 247, 0.45);
    font-size: 9px;
    white-space: nowrap;
    flex: 0 0 auto;
  }

  .swatch {
    width: 11px;
    height: 11px;
    border-radius: 3px;
    border: 1px solid rgba(255, 255, 255, 0.5);
    display: inline-block;
  }
</style>
