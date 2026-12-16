/** 放大镜纯几何 + 色值格式化：与 core `snip::magnifier` 同口径，可直接单测。 */

import type { Point, Rect } from "./types";

/** 方块边长（pt）。 */
export const MAGNIFIER_SIZE = 120;
/** 放大倍数。 */
export const MAGNIFIER_ZOOM = 8;
/** 采样跨度（pt）= 边长 ÷ 倍数。 */
export const MAGNIFIER_SPAN = MAGNIFIER_SIZE / MAGNIFIER_ZOOM;
/** 与光标的间距（pt）。 */
export const MAGNIFIER_GAP = 18;
/** 文案区高度（pt）。 */
export const MAGNIFIER_READOUT_HEIGHT = 44;
/** 屏幕边缘安全距离（pt）。 */
export const MAGNIFIER_MARGIN = 8;

export interface MagnifierPlan {
  /** 底图上的采样源区域（本地点，已夹在屏内）。 */
  source: Rect;
  /** 放大镜方块（本地点）。 */
  dest: Rect;
  /** 光标在方块内的位置（pt）。 */
  crosshair: Point;
  /** 坐标 + 色值文案区。 */
  readout: Rect;
  readoutAbove: boolean;
}

function clamp(value: number, min: number, max: number): number {
  return Math.min(Math.max(value, min), max);
}

/** 规划放大镜：光标旁优先右下，贴边翻到左上；采样区夹在屏内并同步十字位置。 */
export function planMagnifier(
  cursor: Point,
  viewport: { w: number; h: number },
  size = MAGNIFIER_SIZE,
  zoom = MAGNIFIER_ZOOM,
  gap = MAGNIFIER_GAP,
): MagnifierPlan {
  const safeSize = Number.isFinite(size) && size > 0 ? size : MAGNIFIER_SIZE;
  const safeZoom = Number.isFinite(zoom) && zoom > 0 ? zoom : 1;
  const safeGap = Number.isFinite(gap) && gap >= 0 ? gap : MAGNIFIER_GAP;
  const viewW = Math.max(1, viewport.w);
  const viewH = Math.max(1, viewport.h);

  const spanW = Math.min(safeSize / safeZoom, viewW);
  const spanH = Math.min(safeSize / safeZoom, viewH);
  const sourceX = clamp(cursor.x - spanW / 2, 0, Math.max(0, viewW - spanW));
  const sourceY = clamp(cursor.y - spanH / 2, 0, Math.max(0, viewH - spanH));
  const source = { x: sourceX, y: sourceY, w: spanW, h: spanH };

  const readoutNeed = safeSize + 4 + MAGNIFIER_READOUT_HEIGHT;
  const maxX = Math.max(MAGNIFIER_MARGIN, viewW - safeSize - MAGNIFIER_MARGIN);
  let destX = cursor.x + safeGap;
  if (destX + safeSize > viewW - MAGNIFIER_MARGIN) destX = cursor.x - safeGap - safeSize;
  destX = clamp(destX, MAGNIFIER_MARGIN, maxX);

  let readoutAbove = cursor.y + safeGap + readoutNeed + MAGNIFIER_MARGIN > viewH;
  const readoutMinY = MAGNIFIER_MARGIN + MAGNIFIER_READOUT_HEIGHT + 4;
  if (readoutAbove && cursor.y - safeGap - safeSize < readoutMinY) readoutAbove = false;
  const destY = readoutAbove
    ? clamp(cursor.y - safeGap - safeSize, readoutMinY, Math.max(readoutMinY, viewH - safeSize - MAGNIFIER_MARGIN))
    : clamp(cursor.y + safeGap, MAGNIFIER_MARGIN, Math.max(MAGNIFIER_MARGIN, viewH - readoutNeed - MAGNIFIER_MARGIN));

  const dest = { x: destX, y: destY, w: safeSize, h: safeSize };
  const scaleX = source.w > 0 ? safeSize / source.w : safeZoom;
  const scaleY = source.h > 0 ? safeSize / source.h : safeZoom;
  const crosshair = {
    x: (cursor.x - source.x) * scaleX,
    y: (cursor.y - source.y) * scaleY,
  };
  const readoutY = readoutAbove
    ? dest.y - MAGNIFIER_READOUT_HEIGHT - 4
    : dest.y + safeSize + 4;
  const readout = { x: dest.x, y: readoutY, w: safeSize, h: MAGNIFIER_READOUT_HEIGHT };

  return { source, dest, crosshair, readout, readoutAbove };
}

/** 本地点 → 底图像素坐标（不取整，采样时 floor）。 */
export function toPixelPoint(point: Point, scale: number): Point {
  const safe = Number.isFinite(scale) && scale > 0 ? scale : 1;
  return { x: point.x * safe, y: point.y * safe };
}

/** 像素颜色 → `#RRGGBB`（固定六位，alpha 不参与）。 */
export function formatHex(r: number, g: number, b: number): string {
  const part = (value: number) =>
    Math.round(Math.min(Math.max(value, 0), 255))
      .toString(16)
      .padStart(2, "0")
      .toUpperCase();
  return `#${part(r)}${part(g)}${part(b)}`;
}

/** 像素颜色 → `rgb(r, g, b)`（Shift 切换）。 */
export function formatRgb(r: number, g: number, b: number): string {
  const part = (value: number) => Math.round(Math.min(Math.max(value, 0), 255));
  return `rgb(${part(r)}, ${part(g)}, ${part(b)})`;
}
