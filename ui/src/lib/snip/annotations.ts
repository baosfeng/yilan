/** 标注（含气泡 / 贴纸 / 擦除 / 放大镜）的 Canvas 绘制 + 选区压平导出。屏幕与导出共用同一套绘制，保证所见即所得。 */

import { watermarkOrigin } from "./geometry";
import { BUBBLE_CORNER_RADIUS, BUBBLE_FILL, BUBBLE_LINE_HEIGHT, BUBBLE_PADDING, bubbleTail, wrapBubbleLines } from "./bubble.ts";
import { magnifySourceRect } from "./magnify.ts";
import { fontStack } from "./prefs";
import type { Annotation, Point, Rect } from "./types";

export interface RenderOptions {
  /** 整屏截图，马赛克 / 模糊需要它。 */
  backdrop: HTMLImageElement | null;
  /** 底图像素 ÷ 屏幕点（= 覆盖层 URL 里的 scale）。 */
  imageScale: number;
  /** 输出区域（本坐标系）：水印九宫格相对它定位。 */
  area: Rect;
}

export function normRect(a: Point, b: Point): Rect {
  return {
    x: Math.min(a.x, b.x),
    y: Math.min(a.y, b.y),
    w: Math.abs(b.x - a.x),
    h: Math.abs(b.y - a.y),
  };
}

/** 退化判定：与 core `Annotation::is_degenerate` 对齐（阈值 2pt）。 */
export function isDegenerate(annotation: Annotation): boolean {
  switch (annotation.kind) {
    case "text":
      return annotation.text.trim().length === 0;
    case "number":
      return !/^[1-9][0-9]*$/.test(annotation.text.trim());
    case "freehand":
    case "highlight":
      return annotation.points.length < 2;
    case "watermark":
      return annotation.text.trim().length === 0;
    case "bubble": {
      const rect = normRect(annotation.start, annotation.end);
      return annotation.text.trim().length === 0 || rect.w < 2 || rect.h < 2;
    }
    case "sticker": {
      const rect = normRect(annotation.start, annotation.end);
      return !annotation.image || rect.w < 2 || rect.h < 2;
    }
    case "eraser":
      return annotation.points.length < 2;
    case "line":
    case "arrow":
      return Math.hypot(
        annotation.end.x - annotation.start.x,
        annotation.end.y - annotation.start.y,
      ) < 2;
    case "spotlight": {
      const rect = normRect(annotation.start, annotation.end);
      return rect.w < 2 || rect.h < 2;
    }
    default: {
      const rect = normRect(annotation.start, annotation.end);
      return rect.w < 2 || rect.h < 2;
    }
  }
}

let effectSurface: HTMLCanvasElement | null = null;

function effectCanvas(): HTMLCanvasElement {
  if (!effectSurface) effectSurface = document.createElement("canvas");
  return effectSurface;
}

export function drawAnnotations(
  ctx: CanvasRenderingContext2D,
  annotations: Annotation[],
  options: RenderOptions,
): void {
  for (const annotation of [...annotations].sort((a, b) => a.z - b.z)) {
    drawAnnotation(ctx, annotation, options);
  }
}

export function drawAnnotation(
  ctx: CanvasRenderingContext2D,
  annotation: Annotation,
  options: RenderOptions,
): void {
  const style = annotation.style;
  ctx.save();
  ctx.lineCap = "round";
  ctx.lineJoin = "round";
  ctx.strokeStyle = style.color;
  ctx.fillStyle = style.color;
  ctx.lineWidth = Math.max(1, style.lineWidth);
  ctx.setLineDash(style.dashed ? [style.lineWidth * 3, style.lineWidth * 2] : []);
  switch (annotation.kind) {
    case "rectangle":
      drawRect(ctx, normRect(annotation.start, annotation.end), style.filled);
      break;
    case "ellipse":
      drawEllipse(ctx, normRect(annotation.start, annotation.end), style.filled);
      break;
    case "line":
      ctx.beginPath();
      ctx.moveTo(annotation.start.x, annotation.start.y);
      ctx.lineTo(annotation.end.x, annotation.end.y);
      ctx.stroke();
      break;
    case "arrow":
      drawArrow(ctx, annotation);
      break;
    case "freehand":
      drawPath(ctx, annotation.points, annotation.style.smooth === true);
      break;
    case "highlight":
      ctx.globalAlpha = 0.32;
      ctx.lineWidth = Math.max(14, style.lineWidth * 6);
      ctx.setLineDash([]);
      drawPath(
        ctx,
        annotation.points.length > 1 ? annotation.points : [annotation.start, annotation.end],
        annotation.style.smooth === true,
      );
      break;
    case "text":
      drawText(ctx, annotation);
      break;
    case "number":
      drawNumber(ctx, annotation);
      break;
    case "mosaic":
      drawMosaic(ctx, annotation, options);
      break;
    case "blur":
      drawBlur(ctx, annotation, options);
      break;
    case "spotlight":
      drawSpotlight(ctx, annotation, options);
      break;
    case "watermark":
      drawWatermark(ctx, annotation, options);
      break;
    case "magnify":
      drawMagnify(ctx, annotation, options);
      break;
    case "bubble":
      drawSpeechBubble(ctx, annotation);
      break;
    case "sticker":
      drawSticker(ctx, annotation);
      break;
    case "eraser":
      ctx.setLineDash([]);
      ctx.lineWidth = Math.max(12, style.lineWidth * 4);
      drawPath(
        ctx,
        annotation.points.length > 1 ? annotation.points : [annotation.start, annotation.end],
        false,
      );
      break;
    case "crop":
      // 裁剪是选区操作，不是图元。
      break;
  }
  ctx.restore();
}

/** 圆角矩形路径（不自动 fill/stroke；半径夹到短边一半）。 */
function roundRectPath(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  radius: number,
): void {
  const r = Math.max(0, Math.min(radius, w / 2, h / 2));
  ctx.beginPath();
  ctx.moveTo(x + r, y);
  ctx.arcTo(x + w, y, x + w, y + h, r);
  ctx.arcTo(x + w, y + h, x, y + h, r);
  ctx.arcTo(x, y + h, x, y, r);
  ctx.arcTo(x, y, x + w, y, r);
  ctx.closePath();
}

/** 气泡：白色圆角矩形主体 + 左下尾巴 + 自动换行居中文字（与 Rust 口径一致）。 */
function drawSpeechBubble(ctx: CanvasRenderingContext2D, annotation: Annotation): void {
  const rect = normRect(annotation.start, annotation.end);
  if (rect.w < 2 || rect.h < 2) return;
  const style = annotation.style;
  const tail = bubbleTail(rect);
  ctx.save();
  ctx.setLineDash([]);
  ctx.strokeStyle = style.color;
  ctx.fillStyle = BUBBLE_FILL;
  ctx.lineWidth = Math.max(1, style.lineWidth);
  // 画序与 Rust 一致：主体填充 → 主体描边 → 尾巴填充（盖住根部）→ 尾巴两腰描边。
  roundRectPath(ctx, rect.x, rect.y, rect.w, rect.h, BUBBLE_CORNER_RADIUS);
  ctx.fill();
  ctx.stroke();
  ctx.beginPath();
  ctx.moveTo(tail[0].x, tail[0].y);
  ctx.lineTo(tail[1].x, tail[1].y);
  ctx.lineTo(tail[2].x, tail[2].y);
  ctx.closePath();
  ctx.fill();
  ctx.beginPath();
  ctx.moveTo(tail[0].x, tail[0].y);
  ctx.lineTo(tail[1].x, tail[1].y);
  ctx.lineTo(tail[2].x, tail[2].y);
  ctx.stroke();
  // 文字：按测量宽度逐字符折行，每行水平居中，整块垂直居中。
  const size = Math.max(8, style.fontSize);
  ctx.font = `${style.bold ? "600 " : ""}${size}px ${fontStack(style.fontFamily)}`;
  ctx.fillStyle = style.color;
  ctx.textAlign = "left";
  ctx.textBaseline = "top";
  const maxWidth = Math.max(1, rect.w - BUBBLE_PADDING * 2);
  const lines = wrapBubbleLines(annotation.text, maxWidth, (text) => ctx.measureText(text).width);
  const lineHeight = size * BUBBLE_LINE_HEIGHT;
  let y = rect.y + (rect.h - lineHeight * lines.length) / 2;
  for (const line of lines) {
    const lineWidth = ctx.measureText(line).width;
    ctx.fillText(line, rect.x + (rect.w - lineWidth) / 2, y);
    y += lineHeight;
  }
  ctx.restore();
}

// 贴纸图片缓存：同一 data URL 只解码一次；加载完成后通过重绘回调刷新覆盖层。
const stickerImages = new Map<string, HTMLImageElement>();
const stickerPending = new Map<string, Promise<HTMLImageElement | null>>();
let stickerRedraw: (() => void) | null = null;

export function setStickerRedraw(hook: (() => void) | null): void {
  stickerRedraw = hook;
}

export function preloadSticker(src: string): Promise<HTMLImageElement | null> {
  if (!src) return Promise.resolve(null);
  const ready = stickerImages.get(src);
  if (ready) return Promise.resolve(ready);
  const pending = stickerPending.get(src);
  if (pending) return pending;
  if (typeof Image === "undefined") return Promise.resolve(null);
  const promise = new Promise<HTMLImageElement | null>((resolve) => {
    const image = new Image();
    image.onload = () => {
      stickerImages.set(src, image);
      stickerPending.delete(src);
      stickerRedraw?.();
      resolve(image);
    };
    image.onerror = () => {
      stickerPending.delete(src);
      resolve(null);
    };
    image.src = src;
  });
  stickerPending.set(src, promise);
  return promise;
}

function drawSticker(ctx: CanvasRenderingContext2D, annotation: Annotation): void {
  const rect = normRect(annotation.start, annotation.end);
  if (rect.w < 2 || rect.h < 2) return;
  const src = annotation.image ?? "";
  const image = src ? stickerImages.get(src) : undefined;
  if (image && image.naturalWidth > 0) {
    ctx.save();
    ctx.imageSmoothingEnabled = true;
    ctx.drawImage(image, rect.x, rect.y, rect.w, rect.h);
    ctx.restore();
    return;
  }
  // 未解码 / 解码失败：25% 灰占位；成功加载后自动重绘。
  ctx.save();
  ctx.globalAlpha = 0.25;
  ctx.fillStyle = "#8E8E93";
  ctx.fillRect(rect.x, rect.y, rect.w, rect.h);
  ctx.restore();
  if (src && !stickerPending.has(src)) void preloadSticker(src);
}

function drawRect(ctx: CanvasRenderingContext2D, rect: Rect, filled: boolean): void {
  if (filled) {
    ctx.globalAlpha = 0.28;
    ctx.fillRect(rect.x, rect.y, rect.w, rect.h);
    ctx.globalAlpha = 1;
  }
  ctx.strokeRect(rect.x, rect.y, rect.w, rect.h);
}

function drawEllipse(ctx: CanvasRenderingContext2D, rect: Rect, filled: boolean): void {
  ctx.beginPath();
  ctx.ellipse(
    rect.x + rect.w / 2,
    rect.y + rect.h / 2,
    Math.max(0.5, rect.w / 2),
    Math.max(0.5, rect.h / 2),
    0,
    0,
    Math.PI * 2,
  );
  if (filled) {
    ctx.globalAlpha = 0.28;
    ctx.fill();
    ctx.globalAlpha = 1;
  }
  ctx.stroke();
}

function drawArrow(ctx: CanvasRenderingContext2D, annotation: Annotation): void {
  const { start, end } = annotation;
  ctx.beginPath();
  ctx.moveTo(start.x, start.y);
  ctx.lineTo(end.x, end.y);
  ctx.stroke();
  const arrowStyle = annotation.style.arrowStyle ?? "standard";
  drawArrowHead(ctx, annotation, end, start);
  if (arrowStyle === "double") drawArrowHead(ctx, annotation, start, end);
}

/** 箭头头部：经典 / 双向为开放 V 形描边（与 Rust `StrokePath` 对齐），实心为三角填充。 */
function drawArrowHead(
  ctx: CanvasRenderingContext2D,
  annotation: Annotation,
  tip: Point,
  from: Point,
): void {
  const style = annotation.style.arrowStyle ?? "standard";
  const angle = Math.atan2(tip.y - from.y, tip.x - from.x);
  const head = Math.max(10, annotation.style.lineWidth * 4);
  const left = {
    x: tip.x - head * Math.cos(angle - Math.PI / 7),
    y: tip.y - head * Math.sin(angle - Math.PI / 7),
  };
  const right = {
    x: tip.x - head * Math.cos(angle + Math.PI / 7),
    y: tip.y - head * Math.sin(angle + Math.PI / 7),
  };
  ctx.save();
  ctx.setLineDash([]);
  ctx.beginPath();
  if (style === "filled") {
    ctx.moveTo(tip.x, tip.y);
    ctx.lineTo(left.x, left.y);
    ctx.lineTo(right.x, right.y);
    ctx.closePath();
    ctx.fill();
  } else {
    ctx.moveTo(left.x, left.y);
    ctx.lineTo(tip.x, tip.y);
    ctx.lineTo(right.x, right.y);
    ctx.stroke();
  }
  ctx.restore();
}

function drawPath(ctx: CanvasRenderingContext2D, points: Point[], smooth: boolean): void {
  if (points.length < 2) return;
  ctx.beginPath();
  ctx.moveTo(points[0].x, points[0].y);
  if (smooth) {
    for (let index = 1; index < points.length; index += 1) {
      const previous = points[index - 1];
      const current = points[index];
      const midX = (previous.x + current.x) / 2;
      const midY = (previous.y + current.y) / 2;
      ctx.quadraticCurveTo(previous.x, previous.y, midX, midY);
    }
  } else {
    for (let index = 1; index < points.length; index += 1) {
      ctx.lineTo(points[index].x, points[index].y);
    }
  }
  const last = points[points.length - 1];
  ctx.lineTo(last.x, last.y);
  ctx.stroke();
}

function drawText(ctx: CanvasRenderingContext2D, annotation: Annotation): void {
  const style = annotation.style;
  const size = Math.max(8, style.fontSize);
  ctx.font = `${style.bold ? "600 " : ""}${size}px ${fontStack(style.fontFamily)}`;
  ctx.textBaseline = "top";
  ctx.shadowColor = "rgba(0, 0, 0, 0.45)";
  ctx.shadowBlur = 3;
  ctx.save();
  ctx.translate(annotation.start.x, annotation.start.y);
  if (annotation.rotation) ctx.rotate((annotation.rotation * Math.PI) / 180);
  ctx.fillText(annotation.text, 0, 0);
  ctx.restore();
}

function drawNumber(ctx: CanvasRenderingContext2D, annotation: Annotation): void {
  const style = annotation.style;
  const radius = Math.max(11, style.fontSize * 0.78);
  const center = annotation.start;
  ctx.setLineDash([]);
  ctx.beginPath();
  ctx.arc(center.x, center.y, radius, 0, Math.PI * 2);
  ctx.fill();
  ctx.fillStyle = "#FFFFFF";
  ctx.font = `600 ${Math.round(radius * 1.05)}px ${fontStack(style.fontFamily)}`;
  ctx.textAlign = "center";
  ctx.textBaseline = "middle";
  ctx.fillText(annotation.text, center.x, center.y + 0.5);
}

function drawMosaic(
  ctx: CanvasRenderingContext2D,
  annotation: Annotation,
  options: RenderOptions,
): void {
  const rect = normRect(annotation.start, annotation.end);
  if (rect.w < 2 || rect.h < 2) return;
  const block = Math.max(4, annotation.style.block);
  const image = options.backdrop;
  if (!image || image.naturalWidth === 0) {
    ctx.globalAlpha = 0.35;
    ctx.fillRect(rect.x, rect.y, rect.w, rect.h);
    return;
  }
  const columns = Math.max(1, Math.round(rect.w / block));
  const rows = Math.max(1, Math.round(rect.h / block));
  const surface = effectCanvas();
  surface.width = columns;
  surface.height = rows;
  const effect = surface.getContext("2d");
  if (!effect) return;
  effect.imageSmoothingEnabled = false;
  const scale = options.imageScale;
  effect.drawImage(
    image,
    rect.x * scale,
    rect.y * scale,
    rect.w * scale,
    rect.h * scale,
    0,
    0,
    columns,
    rows,
  );
  ctx.save();
  ctx.imageSmoothingEnabled = false;
  ctx.drawImage(surface, rect.x, rect.y, rect.w, rect.h);
  ctx.restore();
}

function drawBlur(
  ctx: CanvasRenderingContext2D,
  annotation: Annotation,
  options: RenderOptions,
): void {
  const rect = normRect(annotation.start, annotation.end);
  if (rect.w < 2 || rect.h < 2) return;
  const image = options.backdrop;
  if (!image || image.naturalWidth === 0) {
    ctx.globalAlpha = 0.35;
    ctx.fillRect(rect.x, rect.y, rect.w, rect.h);
    return;
  }
  const scale = options.imageScale;
  ctx.save();
  ctx.beginPath();
  ctx.rect(rect.x, rect.y, rect.w, rect.h);
  ctx.clip();
  ctx.filter = `blur(${Math.max(2, annotation.style.blurRadius)}px)`;
  ctx.drawImage(image, 0, 0, image.naturalWidth / scale, image.naturalHeight / scale);
  ctx.restore();
}

/**
 * 聚光灯：区域外压暗、区域边缘按羽化软化。
 * 做法：离屏画布铺一层暗色，再用 destination-out + blur 把区域「擦」出来，
 * 最后按输出区域贴回；区域外的压暗量与 core 光栅化同口径（0.55）。
 */
function drawSpotlight(
  ctx: CanvasRenderingContext2D,
  annotation: Annotation,
  options: RenderOptions,
): void {
  const rect = normRect(annotation.start, annotation.end);
  if (rect.w < 2 || rect.h < 2) return;
  const area = options.area;
  const width = Math.max(1, Math.ceil(area.w));
  const height = Math.max(1, Math.ceil(area.h));
  const surface = effectCanvas();
  surface.width = width;
  surface.height = height;
  const effect = surface.getContext("2d");
  if (!effect) return;
  effect.setTransform(1, 0, 0, 1, 0, 0);
  effect.clearRect(0, 0, width, height);
  effect.globalCompositeOperation = "source-over";
  effect.filter = "none";
  effect.fillStyle = `rgba(0, 0, 0, ${SPOTLIGHT_DIM})`;
  effect.fillRect(0, 0, width, height);
  const feather = Number.isFinite(annotation.style.feather)
    ? Math.max(0, annotation.style.feather)
    : 0;
  effect.globalCompositeOperation = "destination-out";
  if (feather > 0) effect.filter = `blur(${feather}px)`;
  effect.fillStyle = "#000";
  effect.fillRect(rect.x - area.x, rect.y - area.y, rect.w, rect.h);
  effect.filter = "none";
  effect.globalCompositeOperation = "source-over";
  ctx.drawImage(surface, area.x, area.y);
}

/** 放大镜：椭圆内从原始底图裁同中心 2x 源区域放大填入，再按当前样式描边。 */
function drawMagnify(
  ctx: CanvasRenderingContext2D,
  annotation: Annotation,
  options: RenderOptions,
): void {
  const rect = normRect(annotation.start, annotation.end);
  if (rect.w < 2 || rect.h < 2) return;
  const cx = rect.x + rect.w / 2;
  const cy = rect.y + rect.h / 2;
  ctx.save();
  ctx.beginPath();
  ctx.ellipse(cx, cy, rect.w / 2, rect.h / 2, 0, 0, Math.PI * 2);
  ctx.clip();
  const image = options.backdrop;
  if (image && image.naturalWidth > 0) {
    const source = magnifySourceRect(rect);
    const scale = options.imageScale;
    ctx.imageSmoothingEnabled = true;
    ctx.drawImage(
      image,
      source.x * scale,
      source.y * scale,
      source.w * scale,
      source.h * scale,
      rect.x,
      rect.y,
      rect.w,
      rect.h,
    );
  } else {
    ctx.globalAlpha = 0.35;
    ctx.fillRect(rect.x, rect.y, rect.w, rect.h);
  }
  ctx.restore();
  // 椭圆描边：颜色 / 线宽取 style；忽略虚线（与 Rust 口径一致）。
  ctx.save();
  ctx.setLineDash([]);
  ctx.beginPath();
  ctx.ellipse(cx, cy, rect.w / 2, rect.h / 2, 0, 0, Math.PI * 2);
  ctx.stroke();
  ctx.restore();
}

/** 水印：九宫格定位 + 透明度；位置算法与 core `watermark_origin` 一致。 */
function drawWatermark(
  ctx: CanvasRenderingContext2D,
  annotation: Annotation,
  options: RenderOptions,
): void {
  const style = annotation.style;
  const size = Math.max(8, style.fontSize);
  ctx.font = `${style.bold ? "600 " : ""}${size}px ${fontStack(style.fontFamily)}`;
  ctx.textAlign = "left";
  ctx.textBaseline = "top";
  const measured = ctx.measureText(annotation.text);
  const origin = watermarkOrigin(annotation.anchor ?? "bottomRight", options.area, {
    w: measured.width,
    h: size * 1.2,
  });
  const opacity = Number.isFinite(style.opacity) ? Math.min(1, Math.max(0, style.opacity)) : 0.32;
  ctx.save();
  ctx.setLineDash([]);
  ctx.globalAlpha = opacity;
  ctx.shadowColor = "rgba(0, 0, 0, 0.35)";
  ctx.shadowBlur = Math.max(1, size / 10);
  ctx.translate(origin.x, origin.y);
  if (annotation.rotation) ctx.rotate((annotation.rotation * Math.PI) / 180);
  ctx.fillStyle = style.color;
  ctx.fillText(annotation.text, 0, 0);
  ctx.restore();
}

/** 聚光灯压暗强度（与 core `SPOTLIGHT_DIM_ALPHA` = 140/255 对齐）。 */
const SPOTLIGHT_DIM = (140 / 255).toFixed(3);

/**
 * 把选区按 scale 压平成 PNG（含标注），返回 base64（不带 data URL 前缀）。
 * 画布尺寸 = 选区像素尺寸，绘制坐标系 = 屏本地点，标注按 scale 放大，全分辨率。
 */
export function flattenSelection(
  image: HTMLImageElement | null,
  rect: Rect,
  annotations: Annotation[],
  scale: number,
): string | null {
  const ratio = Number.isFinite(scale) && scale > 0 ? scale : 1;
  const surface = document.createElement("canvas");
  surface.width = Math.max(1, Math.round(rect.w * ratio));
  surface.height = Math.max(1, Math.round(rect.h * ratio));
  const ctx = surface.getContext("2d");
  if (!ctx) return null;
  ctx.scale(ratio, ratio);
  if (image && image.naturalWidth > 0) {
    ctx.drawImage(
      image,
      rect.x * ratio,
      rect.y * ratio,
      rect.w * ratio,
      rect.h * ratio,
      0,
      0,
      rect.w,
      rect.h,
    );
  }
  ctx.translate(-rect.x, -rect.y);
  drawAnnotations(ctx, annotations, {
    backdrop: image,
    imageScale: ratio,
    area: { x: 0, y: 0, w: rect.w, h: rect.h },
  });
  const url = surface.toDataURL("image/png");
  const index = url.indexOf(",");
  return index >= 0 ? url.slice(index + 1) : null;
}
