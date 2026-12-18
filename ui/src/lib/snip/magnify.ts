/** 放大镜几何（与 core `render::magnify_source` 同口径）：2x，源区域与气泡同中心、宽高各 1/2。 */

import type { Rect } from "./types.ts";

export const MAGNIFY_FACTOR = 2;

export function magnifySourceRect(rect: Rect, factor: number = MAGNIFY_FACTOR): Rect {
  const safe = Number.isFinite(factor) && factor > 0 ? factor : MAGNIFY_FACTOR;
  const w = rect.w / safe;
  const h = rect.h / safe;
  return {
    x: rect.x + (rect.w - w) / 2,
    y: rect.y + (rect.h - h) / 2,
    w,
    h,
  };
}
