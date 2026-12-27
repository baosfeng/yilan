/** 覆盖层画布：底图透出 + 选区外暗化 + 标注。选区框 / 悬停 / 多选 chrome 由 DOM（原型 .snip-sel / .ov-hot / .multi-*）承担。 */

import { drawAnnotations } from "./annotations";
import { annotationBounds } from "./editing";
import type { Annotation, Rect } from "./types";

export interface SceneOptions {
  dpr: number;
  width: number;
  height: number;
  selection: Rect | null;
  annotations: Annotation[];
  /** 正在拖拽、尚未落表的标注。 */
  draft: Annotation | null;
  backdrop: HTMLImageElement | null;
  /** 抓屏像素 ÷ 屏幕点。 */
  scale: number;
  /** 是否绘制选区外暗幕（快速动作 / 取色提示态可不画）。 */
  dim?: boolean;
  /** 保留字段：悬停 / 多选由 DOM 渲染，不再画进画布。 */
  hover?: Rect | null;
  hoverLabel?: string;
  hoverKind?: "window" | "control";
  multi?: { rect: Rect; kind: "window" | "control" }[];
  /** OCR 隐私候选框（本地点）：识别后先标出，确认后由马赛克标注接替。 */
  marks?: SceneMark[];
  /** 选择工具选中的标注：绘制虚线包围盒 + 四角方块（仅覆盖层，不进压平）。 */
  selected?: Annotation | null;
}

export interface SceneMark {
  rect: Rect;
  label: string;
}

export function renderScene(ctx: CanvasRenderingContext2D, options: SceneOptions): void {
  const { dpr, width, height, selection, annotations, draft, backdrop, scale } = options;
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, width, height);
  if (options.dim !== false) {
    ctx.fillStyle = "rgba(6, 8, 12, 0.5)";
    if (!selection) {
      const hover = options.hover;
      if (hover && hover.w > 0 && hover.h > 0) {
        // 悬停窗口 / 控件：把命中的区域挖亮，其余暗化，自动选窗口一目了然。
        ctx.fillRect(0, 0, width, Math.max(0, hover.y));
        ctx.fillRect(0, hover.y + hover.h, width, Math.max(0, height - hover.y - hover.h));
        ctx.fillRect(0, hover.y, Math.max(0, hover.x), hover.h);
        ctx.fillRect(hover.x + hover.w, hover.y, Math.max(0, width - hover.x - hover.w), hover.h);
        return;
      }
      ctx.fillRect(0, 0, width, height);
      return;
    }
    ctx.fillRect(0, 0, width, Math.max(0, selection.y));
    ctx.fillRect(0, selection.y + selection.h, width, Math.max(0, height - selection.y - selection.h));
    ctx.fillRect(0, selection.y, Math.max(0, selection.x), selection.h);
    ctx.fillRect(
      selection.x + selection.w,
      selection.y,
      Math.max(0, width - selection.x - selection.w),
      selection.h,
    );
  } else if (!selection) {
    return;
  }
  ctx.save();
  ctx.beginPath();
  ctx.rect(selection.x, selection.y, selection.w, selection.h);
  ctx.clip();
  drawAnnotations(ctx, annotations, { backdrop, imageScale: scale, area: selection });
  if (draft) drawAnnotations(ctx, [draft], { backdrop, imageScale: scale, area: selection });
  if (options.selected) drawAnnotationChrome(ctx, options.selected, selection);
  ctx.restore();
  if (options.marks?.length) drawMarks(ctx, options.marks);
}

/** 选中标注的轮廓：包围盒外扩 2pt 的蓝色虚线框 + 四角 5pt 方块。 */
function drawAnnotationChrome(ctx: CanvasRenderingContext2D, annotation: Annotation, area: Rect): void {
  const bounds = annotationBounds(annotation, area);
  if (bounds.w <= 0 && bounds.h <= 0) return;
  const x = bounds.x - 2;
  const y = bounds.y - 2;
  const w = Math.max(1, bounds.w + 4);
  const h = Math.max(1, bounds.h + 4);
  ctx.save();
  ctx.setLineDash([5, 4]);
  ctx.lineWidth = 1.5;
  ctx.strokeStyle = "#0A84FF";
  ctx.strokeRect(x, y, w, h);
  ctx.setLineDash([]);
  ctx.fillStyle = "#0A84FF";
  ctx.strokeStyle = "rgba(255, 255, 255, 0.95)";
  ctx.lineWidth = 1;
  for (const point of [
    { x, y },
    { x: x + w, y },
    { x, y: y + h },
    { x: x + w, y: y + h },
  ]) {
    ctx.fillRect(point.x - 2.5, point.y - 2.5, 5, 5);
    ctx.strokeRect(point.x - 2.5, point.y - 2.5, 5, 5);
  }
  ctx.restore();
}

/** 隐私候选框：琥珀色虚线框 + 类别小标签（不写入标注，确认后才变马赛克）。 */
function drawMarks(ctx: CanvasRenderingContext2D, marks: SceneMark[]): void {
  ctx.save();
  for (const mark of marks) {
    if (mark.rect.w < 1 || mark.rect.h < 1) continue;
    ctx.fillStyle = "rgba(255, 159, 10, 0.10)";
    ctx.fillRect(mark.rect.x, mark.rect.y, mark.rect.w, mark.rect.h);
    ctx.strokeStyle = "#FF9F0A";
    ctx.lineWidth = 1.5;
    ctx.setLineDash([4, 3]);
    ctx.strokeRect(
      mark.rect.x + 0.75,
      mark.rect.y + 0.75,
      Math.max(0, mark.rect.w - 1.5),
      Math.max(0, mark.rect.h - 1.5),
    );
    ctx.setLineDash([]);
    if (mark.label) {
      ctx.font = '600 10px -apple-system, "PingFang SC", sans-serif';
      ctx.textAlign = "left";
      ctx.textBaseline = "middle";
      const pillWidth = ctx.measureText(mark.label).width + 10;
      const pillHeight = 15;
      const x = Math.max(2, mark.rect.x);
      const y = Math.max(2, mark.rect.y - pillHeight - 2);
      ctx.fillStyle = "rgba(255, 159, 10, 0.94)";
      roundRect(ctx, x, y, pillWidth, pillHeight, 4);
      ctx.fillStyle = "#1c1c1e";
      ctx.fillText(mark.label, x + 5, y + pillHeight / 2 + 0.5);
    }
  }
  ctx.restore();
}

function roundRect(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  r: number,
): void {
  ctx.beginPath();
  ctx.moveTo(x + r, y);
  ctx.arcTo(x + w, y, x + w, y + h, r);
  ctx.arcTo(x + w, y + h, x, y + h, r);
  ctx.arcTo(x, y + h, x, y, r);
  ctx.arcTo(x, y, x + w, y, r);
  ctx.closePath();
  ctx.fill();
}
