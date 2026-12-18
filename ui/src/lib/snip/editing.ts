/** M16.3 选择 / 移动 / 样式纯逻辑：与覆盖层 Canvas 同坐标系（屏本地点），无 DOM / Tauri 依赖。 */

import { watermarkOrigin } from "./geometry.ts";
import type { Annotation, AnnotationStyle, Point, Rect } from "./types.ts";

/** 命中容差（点）：包围盒向四周外扩后做点包含。 */
export const HIT_TOLERANCE = 6;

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
    case "highlight": {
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
