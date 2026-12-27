/** M24 D8：方向键微调纯函数（选区夹在屏幕内，标注对象夹在当前选区内）。 */

import { annotationBounds, clampMoveDelta, translateAnnotation } from "./editing.ts";
import { clampRect, translateRect } from "./geometry.ts";
import type { Annotation, Rect } from "./types.ts";

/** 移动选区：平移后夹在屏幕内（尺寸不变，贴边即停）。 */
export function nudgeSelection(selection: Rect, dx: number, dy: number, viewport: { w: number; h: number }): Rect {
  return clampRect(translateRect(selection, dx, dy), viewport.w, viewport.h);
}

/**
 * 移动选中标注对象：按对象包围盒夹在当前选区内；位移被边界完全吃掉时返回 null（不改动）。
 */
export function nudgeAnnotation(annotation: Annotation, dx: number, dy: number, area: Rect): Annotation | null {
  const moved = clampMoveDelta(annotationBounds(annotation, area), area, dx, dy);
  if (moved.x === 0 && moved.y === 0) return null;
  return translateAnnotation(annotation, moved.x, moved.y);
}
