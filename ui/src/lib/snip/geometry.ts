/** 覆盖层纯几何：选区归一 / 八向手柄 / 像素换算。无 DOM、无 Tauri，可直接单测。 */

import type { Handle, Point, Rect, WatermarkAnchor } from "./types";

/** 手柄命中半径（点），与 core `HANDLE_ANCHOR` 一致。 */
export const HANDLE_ANCHOR = 8;
/** 选区最小边长（点），与 core `MIN_SELECTION_SIDE` 一致。 */
export const MIN_SELECTION_SIDE = 1;

/** 两点 → 正矩形（反向拖拽不出负宽高）。 */
export function dragRect(a: Point, b: Point): Rect {
  return {
    x: Math.min(a.x, b.x),
    y: Math.min(a.y, b.y),
    w: Math.abs(b.x - a.x),
    h: Math.abs(b.y - a.y),
  };
}

/** 夹到屏幕内（先夹尺寸再夹原点，避免移动出界）。 */
export function clampRect(rect: Rect, screenW: number, screenH: number): Rect {
  const w = Math.min(rect.w, screenW);
  const h = Math.min(rect.h, screenH);
  return {
    x: Math.min(Math.max(rect.x, 0), screenW - w),
    y: Math.min(Math.max(rect.y, 0), screenH - h),
    w,
    h,
  };
}

export function translateRect(rect: Rect, dx: number, dy: number): Rect {
  return { ...rect, x: rect.x + dx, y: rect.y + dy };
}

export function rectContains(rect: Rect, p: Point): boolean {
  return p.x >= rect.x && p.x <= rect.x + rect.w && p.y >= rect.y && p.y <= rect.y + rect.h;
}

/** 八向手柄命中：先角后边，超出容差返回 null。 */
export function hitHandle(
  rect: Rect,
  p: Point,
  tolerance: number = HANDLE_ANCHOR,
): Handle | null {
  const left = rect.x;
  const right = rect.x + rect.w;
  const top = rect.y;
  const bottom = rect.y + rect.h;
  const nearLeft = Math.abs(p.x - left) <= tolerance;
  const nearRight = Math.abs(p.x - right) <= tolerance;
  const nearTop = Math.abs(p.y - top) <= tolerance;
  const nearBottom = Math.abs(p.y - bottom) <= tolerance;
  const withinX = p.x >= left - tolerance && p.x <= right + tolerance;
  const withinY = p.y >= top - tolerance && p.y <= bottom + tolerance;
  if (!withinX || !withinY) return null;
  if (nearLeft && nearTop) return "nw";
  if (nearRight && nearTop) return "ne";
  if (nearLeft && nearBottom) return "sw";
  if (nearRight && nearBottom) return "se";
  if (nearTop) return "n";
  if (nearBottom) return "s";
  if (nearLeft) return "w";
  if (nearRight) return "e";
  return null;
}

/** 拖手柄：只动被拖的边，对边固定；短于最小值时不动那条边。 */
export function resizeRect(
  rect: Rect,
  handle: Handle,
  p: Point,
  min: number = MIN_SELECTION_SIDE,
): Rect {
  let left = rect.x;
  let top = rect.y;
  let right = rect.x + rect.w;
  let bottom = rect.y + rect.h;
  if (handle.includes("w")) left = Math.min(p.x, right - min);
  if (handle.includes("e")) right = Math.max(p.x, left + min);
  if (handle.includes("n")) top = Math.min(p.y, bottom - min);
  if (handle.includes("s")) bottom = Math.max(p.y, top + min);
  return { x: left, y: top, w: right - left, h: bottom - top };
}

/** 选区 → 输出像素尺寸：按 scale 四舍五入，至少 1px（core `pixel_size` 同口径）。 */
export function pixelSize(rect: Rect, scale: number): { w: number; h: number } {
  const safe = Number.isFinite(scale) && scale > 0 ? scale : 1;
  return {
    w: Math.max(1, Math.round(rect.w * safe)),
    h: Math.max(1, Math.round(rect.h * safe)),
  };
}

/** 尺寸标签文案：`宽 × 高`（像素）。 */
export function formatSize(rect: Rect, scale: number): string {
  const size = pixelSize(rect, scale);
  return `${size.w} × ${size.h}`;
}

/** 本地点 → 像素点（core `point_to_pixel` 同口径）。 */
export function pointToPixel(p: Point, scale: number): Point {
  const safe = Number.isFinite(scale) && scale > 0 ? scale : 1;
  return { x: p.x * safe, y: p.y * safe };
}

/** 标注点 → 裁剪坐标系：先减选区原点，再乘 scale（契约 §3 第 5 条，两步缺一偏）。 */
export function composePoint(p: Point, selectionOrigin: Point, scale: number): Point {
  const safe = Number.isFinite(scale) && scale > 0 ? scale : 1;
  return {
    x: (p.x - selectionOrigin.x) * safe,
    y: (p.y - selectionOrigin.y) * safe,
  };
}

/** 水印到输出图边缘的留白（点），与 core `WATERMARK_MARGIN` 同口径。 */
export const WATERMARK_MARGIN = 24;

/**
 * 水印九宫格原点：`area` 是输出区域（与本轮绘制同坐标系），`text` 是文本尺寸。
 * 与 core `render::watermark_origin` 同一算法（边距为负按 0）。
 */
export function watermarkOrigin(
  anchor: WatermarkAnchor,
  area: Rect,
  text: { w: number; h: number },
  margin: number = WATERMARK_MARGIN,
): Point {
  const gap = Number.isFinite(margin) ? Math.max(0, margin) : 0;
  const column = anchor === "topLeft" || anchor === "middleLeft" || anchor === "bottomLeft" ? 0
    : anchor === "topCenter" || anchor === "center" || anchor === "bottomCenter" ? 1
      : 2;
  const row = anchor === "topLeft" || anchor === "topCenter" || anchor === "topRight" ? 0
    : anchor === "middleLeft" || anchor === "center" || anchor === "middleRight" ? 1
      : 2;
  const x = column === 0 ? area.x + gap
    : column === 1 ? area.x + (area.w - text.w) / 2
      : area.x + area.w - gap - text.w;
  const y = row === 0 ? area.y + gap
    : row === 1 ? area.y + (area.h - text.h) / 2
      : area.y + area.h - gap - text.h;
  return { x, y };
}

/** 序列号 = 已有最大值 + 1（删中间号不重排）。 */
export function nextNumber(annotations: { kind: string; text: string }[]): number {
  let max = 0;
  for (const annotation of annotations) {
    if (annotation.kind !== "number") continue;
    const value = Number.parseInt(annotation.text, 10);
    if (Number.isFinite(value) && value > max) max = value;
  }
  return max + 1;
}