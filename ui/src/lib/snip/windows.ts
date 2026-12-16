/** 窗口命中：窗口列表来自 Rust core（已过滤、裁到屏内、本地点、前后序）。 */

import type { Point, Rect, WindowView } from "./types";

/** Dock 贴边带宽度（pt），与 core `DOCK_BAND` 一致。 */
export const DOCK_BAND = 96;

/** 最近一条屏边的 96pt 贴边带；不在带内返回 null。 */
export function dockBand(
  viewport: { w: number; h: number },
  point: Point,
  band = DOCK_BAND,
): Rect | null {
  if (point.x < 0 || point.y < 0 || point.x > viewport.w || point.y > viewport.h) return null;
  const distances: { distance: number; rect: Rect }[] = [
    { distance: point.x, rect: { x: 0, y: 0, w: Math.min(band, viewport.w), h: viewport.h } },
    {
      distance: viewport.w - point.x,
      rect: { x: viewport.w - Math.min(band, viewport.w), y: 0, w: Math.min(band, viewport.w), h: viewport.h },
    },
    { distance: point.y, rect: { x: 0, y: 0, w: viewport.w, h: Math.min(band, viewport.h) } },
    {
      distance: viewport.h - point.y,
      rect: { x: 0, y: viewport.h - Math.min(band, viewport.h), w: viewport.w, h: Math.min(band, viewport.h) },
    },
  ];
  let best = distances[0];
  for (const item of distances) if (item.distance < best.distance) best = item;
  return best.distance <= band ? best.rect : null;
}

/** 命中窗口：整屏 Dock 容器只在贴边带内命中；其余按前后序取第一个包含该点者。 */
export function hitWindow(
  windows: WindowView[],
  point: Point,
  viewport: { w: number; h: number },
): WindowView | null {
  const dock = windows.find((item) => item.dock);
  if (dock && dockBand(viewport, point)) return dock;
  return (
    windows.find(
      (item) =>
        !item.dock &&
        point.x >= item.x &&
        point.x <= item.x + item.w &&
        point.y >= item.y &&
        point.y <= item.y + item.h,
    ) ?? null
  );
}

/** 命中窗口的最终选区：Dock 取贴边带，其余取窗口 frame。 */
export function selectionForWindow(
  window: WindowView | null,
  point: Point,
  viewport: { w: number; h: number },
): Rect | null {
  if (!window) return null;
  if (window.dock) return dockBand(viewport, point);
  return { x: window.x, y: window.y, w: window.w, h: window.h };
}

/** Tab 循环：空表返回 null；正向从 0 开始、反向从末尾开始。 */
export function cycleWindow(
  windows: WindowView[],
  current: number | null,
  step = 1,
): number | null {
  if (windows.length === 0) return null;
  const len = windows.length;
  const start = current === null ? (step >= 0 ? -1 : 0) : current;
  return ((start + step) % len + len) % len;
}
