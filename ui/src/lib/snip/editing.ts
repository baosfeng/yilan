/** M16.3/M16.4 选择 / 移动 / 缩放 / 复制 / 层级 / 样式纯逻辑：与覆盖层 Canvas 同坐标系（屏本地点），无 DOM / Tauri 依赖。 */

import { HANDLE_ANCHOR, resizeRect, watermarkOrigin } from "./geometry.ts";
import type { Annotation, AnnotationStyle, Handle, Point, Rect } from "./types.ts";

/** 命中容差（点）：包围盒向四周外扩后做点包含。 */
export const HIT_TOLERANCE = 6;
/** 对象缩放手柄的最小边长（点）。 */
export const MIN_ANNOTATION_SIDE = 8;
/** 字号可调范围（对象缩放 / 工具栏样式共用）。 */
export const ANNOTATION_FONT_MIN = 8;
export const ANNOTATION_FONT_MAX = 200;

function normRect(a: Point, b: Point): Rect {
  return {
    x: Math.min(a.x, b.x),
    y: Math.min(a.y, b.y),
    w: Math.abs(b.x - a.x),
    h: Math.abs(b.y - a.y),
  };
}

function textSize(annotation: Annotation): { w: number; h: number } {
  const size = Math.max(8, annotation.style.fontSize);
  return { w: Math.max(size, [...annotation.text].length * size * 0.6), h: size * 1.2 };
}

/** 标注包围盒（点）。文字 / 序号 / 水印按渲染参数近似；水印需要 area（选区）定位。 */
export function annotationBounds(annotation: Annotation, area?: Rect | null): Rect {
  switch (annotation.kind) {
    case "text": {
      const size = textSize(annotation);
      return { x: annotation.start.x, y: annotation.start.y, w: size.w, h: size.h };
    }
    case "number": {
      const radius = Math.max(11, annotation.style.fontSize * 0.78);
      return {
        x: annotation.start.x - radius,
        y: annotation.start.y - radius,
        w: radius * 2,
        h: radius * 2,
      };
    }
    case "watermark": {
      if (!area) return { x: annotation.start.x, y: annotation.start.y, w: 0, h: 0 };
      const size = textSize(annotation);
      const origin = watermarkOrigin(annotation.anchor ?? "bottomRight", area, size);
      return { x: origin.x, y: origin.y, w: size.w, h: size.h };
    }
    case "freehand":
    case "highlight":
    case "eraser": {
      const points = annotation.points.length > 0 ? annotation.points : [annotation.start, annotation.end];
      let minX = points[0].x;
      let minY = points[0].y;
      let maxX = points[0].x;
      let maxY = points[0].y;
      for (const point of points) {
        minX = Math.min(minX, point.x);
        minY = Math.min(minY, point.y);
        maxX = Math.max(maxX, point.x);
        maxY = Math.max(maxY, point.y);
      }
      return { x: minX, y: minY, w: maxX - minX, h: maxY - minY };
    }
    default:
      return normRect(annotation.start, annotation.end);
  }
}

/** 点选：按 z 降序（同 z 取数组靠后者），包围盒外扩 tolerance 后命中第一条标注。 */
export function hitAnnotation(
  annotations: Annotation[],
  point: Point,
  area?: Rect | null,
  tolerance: number = HIT_TOLERANCE,
): Annotation | null {
  const ordered = annotations
    .map((annotation, index) => ({ annotation, index }))
    .sort((left, right) => right.annotation.z - left.annotation.z || right.index - left.index);
  for (const entry of ordered) {
    const annotation = entry.annotation;
    if (annotation.kind === "watermark" && !area) continue;
    const bounds = annotationBounds(annotation, area);
    if (
      point.x >= bounds.x - tolerance &&
      point.x <= bounds.x + bounds.w + tolerance &&
      point.y >= bounds.y - tolerance &&
      point.y <= bounds.y + bounds.h + tolerance
    ) {
      return annotation;
    }
  }
  return null;
}

/** 平移标注：start / end / points 一起动，尺寸 / 样式 / 文字不变。 */
export function translateAnnotation(annotation: Annotation, dx: number, dy: number): Annotation {
  return {
    ...annotation,
    start: { x: annotation.start.x + dx, y: annotation.start.y + dy },
    end: { x: annotation.end.x + dx, y: annotation.end.y + dy },
    points: annotation.points.map((point) => ({ x: point.x + dx, y: point.y + dy })),
  };
}

/** 移动位移夹取：让 bounds 留在 area 内；bounds 比 area 大（或数据非有限）时该轴归零。 */
export function clampMoveDelta(bounds: Rect, area: Rect, dx: number, dy: number): Point {
  const axis = (delta: number, start: number, size: number, areaStart: number, areaSize: number): number => {
    if (![delta, start, size, areaStart, areaSize].every(Number.isFinite) || areaSize <= 0) return 0;
    if (size >= areaSize || size < 0) return 0;
    return Math.min(Math.max(delta, areaStart - start), areaStart + areaSize - (start + size));
  };
  return {
    x: axis(dx, bounds.x, bounds.w, area.x, area.w),
    y: axis(dy, bounds.y, bounds.h, area.y, area.h),
  };
}

export function deleteAnnotation(annotations: Annotation[], id: number): Annotation[] {
  return annotations.filter((annotation) => annotation.id !== id);
}

/** 仅改给定样式字段，返回新数组（不原地改）。 */
export function updateAnnotationStyle(
  annotations: Annotation[],
  id: number,
  patch: Partial<AnnotationStyle>,
): Annotation[] {
  return annotations.map((annotation) =>
    annotation.id === id
      ? { ...annotation, style: { ...annotation.style, ...patch } }
      : annotation,
  );
}

/** 四角手柄命中（与 renderScene 画的四角方块一致）：距离角点 <= tolerance 取最近者。 */
export function hitAnnotationHandle(
  annotation: Annotation,
  point: Point,
  area?: Rect | null,
  tolerance: number = HANDLE_ANCHOR,
): Handle | null {
  if (annotation.kind === "watermark") return null;
  const bounds = annotationBounds(annotation, area);
  if (!(bounds.w > 0 && bounds.h > 0)) return null;
  const corners: { handle: Handle; point: Point }[] = [
    { handle: "nw", point: { x: bounds.x, y: bounds.y } },
    { handle: "ne", point: { x: bounds.x + bounds.w, y: bounds.y } },
    { handle: "sw", point: { x: bounds.x, y: bounds.y + bounds.h } },
    { handle: "se", point: { x: bounds.x + bounds.w, y: bounds.y + bounds.h } },
  ];
  let best: Handle | null = null;
  let bestDistance = tolerance;
  for (const corner of corners) {
    const distance = Math.hypot(point.x - corner.point.x, point.y - corner.point.y);
    if (distance <= bestDistance) {
      best = corner.handle;
      bestDistance = distance;
    }
  }
  return best;
}

function clampFontSize(value: number): number {
  return Math.min(ANNOTATION_FONT_MAX, Math.max(ANNOTATION_FONT_MIN, Math.round(value)));
}

/** 拖四角手柄缩放对象（纯函数）：bbox 用 `resizeRect`，目标点夹到 `area` 内。
 * 轨迹型 / 区域型按新旧 bbox 线性映射所有点；text 按高度比、number 按宽度比缩放字号；
 * watermark 不参与缩放（原样返回）。 */
export function resizedAnnotation(
  annotation: Annotation,
  handle: Handle,
  point: Point,
  area?: Rect | null,
): Annotation {
  if (annotation.kind === "watermark") return annotation;
  const bounds = annotationBounds(annotation, area);
  if (!(bounds.w > 0 && bounds.h > 0)) return annotation;
  const target = area
    ? {
        x: Math.min(Math.max(point.x, area.x), area.x + area.w),
        y: Math.min(Math.max(point.y, area.y), area.y + area.h),
      }
    : point;
  const next = resizeRect(bounds, handle, target, MIN_ANNOTATION_SIDE);
  if (annotation.kind === "text") {
    const ratio = next.h / bounds.h;
    const fontSize = clampFontSize(annotation.style.fontSize * ratio);
    const start = { x: next.x, y: next.y };
    return { ...annotation, start, end: { ...start }, style: { ...annotation.style, fontSize } };
  }
  if (annotation.kind === "number") {
    const ratio = next.w / bounds.w;
    const fontSize = clampFontSize(annotation.style.fontSize * ratio);
    const center = { x: next.x + next.w / 2, y: next.y + next.h / 2 };
    return { ...annotation, start: center, end: { ...center }, style: { ...annotation.style, fontSize } };
  }
  const mapPoint = (p: Point): Point => ({
    x: bounds.w > 0 ? next.x + ((p.x - bounds.x) / bounds.w) * next.w : next.x,
    y: bounds.h > 0 ? next.y + ((p.y - bounds.y) / bounds.h) * next.h : next.y,
  });
  return {
    ...annotation,
    start: mapPoint(annotation.start),
    end: mapPoint(annotation.end),
    points: annotation.points.map(mapPoint),
  };
}

/** 复制选中标注：新 id、z = 现有最大 + 1、默认偏移 (12,12) 并夹在选区内。 */
export function duplicateAnnotation(
  annotations: Annotation[],
  id: number,
  newId: number,
  dx: number = 12,
  dy: number = 12,
  area?: Rect | null,
): Annotation[] {
  const source = annotations.find((annotation) => annotation.id === id);
  if (!source) return annotations;
  const delta = area ? clampMoveDelta(annotationBounds(source, area), area, dx, dy) : { x: dx, y: dy };
  const copy = translateAnnotation(source, delta.x, delta.y);
  const z = annotations.reduce((max, annotation) => Math.max(max, annotation.z), 0) + 1;
  return [...annotations, { ...copy, id: newId, z, style: { ...copy.style } }];
}

/** 层级上移：与最近的更高 z 互换；没有更高层则不变。 */
export function raiseAnnotation(annotations: Annotation[], id: number): Annotation[] {
  const target = annotations.find((annotation) => annotation.id === id);
  if (!target) return annotations;
  const higher = annotations
    .filter((annotation) => annotation.z > target.z)
    .map((annotation) => annotation.z);
  if (higher.length === 0) return annotations;
  const next = Math.min(...higher);
  return annotations.map((annotation) =>
    annotation.id === target.id
      ? { ...annotation, z: next }
      : annotation.z === next
        ? { ...annotation, z: target.z }
        : annotation,
  );
}

/** 层级下移：与最近的更低 z 互换；已在最底层则不变。 */
export function lowerAnnotation(annotations: Annotation[], id: number): Annotation[] {
  const target = annotations.find((annotation) => annotation.id === id);
  if (!target) return annotations;
  const lower = annotations
    .filter((annotation) => annotation.z < target.z)
    .map((annotation) => annotation.z);
  if (lower.length === 0) return annotations;
  const previous = Math.max(...lower);
  return annotations.map((annotation) =>
    annotation.id === target.id
      ? { ...annotation, z: previous }
      : annotation.z === previous
        ? { ...annotation, z: target.z }
        : annotation,
  );
}
