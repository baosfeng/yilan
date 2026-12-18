/** 覆盖层绘制：底图透出 + 选区外暗化 + 边框/手柄/尺寸标签 + 标注。 */

import { drawAnnotations } from "./annotations";
import { annotationBounds } from "./editing";
import { formatSize } from "./geometry";
import type { Annotation, Point, Rect } from "./types";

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
  /** 悬停高亮的窗口 frame（本地点）；无选区时绘制。 */
  hover: Rect | null;
  /** 悬停窗口的归属文案（owner / title）。 */
  hoverLabel: string;
  /** 悬停层：窗口蓝色 / 控件绿色细线（缺省 window）。 */
  hoverKind?: "window" | "control";
  /** 多选态（Shift+click）：多个框 + 编号。 */
  multi?: SceneMulti[];
  /** OCR 隐私候选框（本地点）：识别后先标出，确认后由马赛克标注接替。 */
  marks?: SceneMark[];
  /** 选择工具选中的标注：绘制虚线包围盒 + 四角方块（仅覆盖层，不进压平）。 */
  selected?: Annotation | null;
}

export interface SceneMark {
  rect: Rect;
  label: string;
}

export interface SceneMulti {
  rect: Rect;
  kind: "window" | "control";
}

export function renderScene(ctx: CanvasRenderingContext2D, options: SceneOptions): void {
  const { dpr, width, height, selection, annotations, draft, backdrop, scale, hover, hoverLabel } =
    options;
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, width, height);
  ctx.fillStyle = "rgba(6, 8, 12, 0.45)";
  if (!selection) {
    ctx.fillRect(0, 0, width, height);
    if (options.multi?.length) drawMulti(ctx, options.multi, width, height);
    if (hover) drawHover(ctx, hover, width, height, scale, hoverLabel, options.hoverKind ?? "window");
    return;
  }
  ctx.fillRect(0, 0, width, Math.max(0, selection.y));
  ctx.fillRect(
    0,
    selection.y + selection.h,
    width,
    Math.max(0, height - selection.y - selection.h),
  );
  ctx.fillRect(0, selection.y, Math.max(0, selection.x), selection.h);
  ctx.fillRect(
    selection.x + selection.w,
    selection.y,
    Math.max(0, width - selection.x - selection.w),
    selection.h,
  );
  ctx.save();
  ctx.beginPath();
  ctx.rect(selection.x, selection.y, selection.w, selection.h);
  ctx.clip();
  const area = selection;
  drawAnnotations(ctx, annotations, { backdrop, imageScale: scale, area });
  if (draft) drawAnnotations(ctx, [draft], { backdrop, imageScale: scale, area });
  if (options.selected) drawAnnotationChrome(ctx, options.selected, area);
  ctx.restore();
  drawSelectionChrome(ctx, selection, width, height, scale);
  if (options.marks?.length) drawMarks(ctx, options.marks);
}

/** 选中标注的轮廓：包围盒外扩 2pt 的蓝色虚线框 + 四角 5pt 方块。 */
function drawAnnotationChrome(
  ctx: CanvasRenderingContext2D,
  annotation: Annotation,
  area: Rect,
): void {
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

/** 悬停窗口：蓝色内描边 + 半透明填充 + 尺寸/归属标签（尺寸按输出像素算）。 */
function drawHover(
  ctx: CanvasRenderingContext2D,
  hover: Rect,
  width: number,
  height: number,
  scale: number,
  labelText: string,
  kind: "window" | "control" = "window",
): void {
  ctx.save();
  ctx.setLineDash([]);
  const control = kind === "control";
  ctx.fillStyle = control ? "rgba(48, 209, 88, 0.12)" : "rgba(10, 132, 255, 0.12)";
  ctx.fillRect(hover.x, hover.y, hover.w, hover.h);
  ctx.strokeStyle = control ? "#30D158" : "#0A84FF";
  ctx.lineWidth = control ? 1.5 : 2;
  ctx.strokeRect(hover.x + 1, hover.y + 1, Math.max(0, hover.w - 2), Math.max(0, hover.h - 2));

  const size = formatSize(hover, scale);
  const label = labelText ? `${size}  ${labelText}` : size;
  ctx.font = '600 11px -apple-system, "PingFang SC", sans-serif';
  ctx.textAlign = "left";
  ctx.textBaseline = "middle";
  const boxWidth = Math.min(ctx.measureText(label).width + 14, Math.max(60, width - 8));
  const boxHeight = 22;
  let boxX = hover.x;
  let boxY = hover.y - boxHeight - 6;
  if (boxY < 4) boxY = hover.y + 6;
  boxY = Math.min(Math.max(4, boxY), height - boxHeight - 4);
  boxX = Math.min(Math.max(4, boxX), width - boxWidth - 4);
  ctx.fillStyle = control ? "rgba(36, 138, 61, 0.94)" : "rgba(10, 132, 255, 0.92)";
  roundRect(ctx, boxX, boxY, boxWidth, boxHeight, 5);
  ctx.fillStyle = "#ffffff";
  ctx.fillText(label, boxX + 7, boxY + boxHeight / 2 + 0.5, boxWidth - 14);
  ctx.restore();
}

/** 多选态：每个区域一个描边 + 左上角编号 pill（控件绿 / 窗口蓝）。 */
function drawMulti(
  ctx: CanvasRenderingContext2D,
  items: SceneMulti[],
  width: number,
  height: number,
): void {
  ctx.save();
  items.forEach((item, index) => {
    const rect = item.rect;
    if (rect.w < 1 || rect.h < 1) return;
    const control = item.kind === "control";
    const color = control ? "#30D158" : "#0A84FF";
    ctx.setLineDash([]);
    ctx.fillStyle = control ? "rgba(48, 209, 88, 0.14)" : "rgba(10, 132, 255, 0.14)";
    ctx.fillRect(rect.x, rect.y, rect.w, rect.h);
    ctx.strokeStyle = color;
    ctx.lineWidth = 2;
    ctx.strokeRect(
      rect.x + 1,
      rect.y + 1,
      Math.max(0, rect.w - 2),
      Math.max(0, rect.h - 2),
    );
    const badge = 20;
    let bx = rect.x + 4;
    let by = rect.y + 4;
    if (bx + badge > width - 4) bx = Math.max(4, rect.x + rect.w - badge - 4);
    if (by + badge > height - 4) by = Math.max(4, rect.y + rect.h - badge - 4);
    ctx.fillStyle = color;
    roundRect(ctx, bx, by, badge, badge, 4);
    ctx.fillStyle = "#ffffff";
    ctx.font = '700 12px -apple-system, "PingFang SC", sans-serif';
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    ctx.fillText(String(index + 1), bx + badge / 2, by + badge / 2 + 0.5);
  });
  ctx.restore();
}

function drawSelectionChrome(
  ctx: CanvasRenderingContext2D,
  selected: Rect,
  width: number,
  height: number,
  scale: number,
): void {
  ctx.save();
  ctx.setLineDash([]);
  ctx.strokeStyle = "rgba(255, 255, 255, 0.96)";
  ctx.lineWidth = 1.5;
  ctx.strokeRect(selected.x + 0.75, selected.y + 0.75, selected.w - 1.5, selected.h - 1.5);
  if (selected.w >= 40 && selected.h >= 40) {
    const points: Point[] = [
      { x: selected.x, y: selected.y },
      { x: selected.x + selected.w / 2, y: selected.y },
      { x: selected.x + selected.w, y: selected.y },
      { x: selected.x + selected.w, y: selected.y + selected.h / 2 },
      { x: selected.x + selected.w, y: selected.y + selected.h },
      { x: selected.x + selected.w / 2, y: selected.y + selected.h },
      { x: selected.x, y: selected.y + selected.h },
      { x: selected.x, y: selected.y + selected.h / 2 },
    ];
    ctx.fillStyle = "#ffffff";
    ctx.strokeStyle = "rgba(0, 0, 0, 0.55)";
    ctx.lineWidth = 1;
    for (const point of points) {
      ctx.beginPath();
      ctx.rect(point.x - 3, point.y - 3, 6, 6);
      ctx.fill();
      ctx.stroke();
    }
  }
  const label = formatSize(selected, scale);
  ctx.font = '600 11px -apple-system, "PingFang SC", sans-serif';
  ctx.textAlign = "left";
  ctx.textBaseline = "middle";
  const boxWidth = ctx.measureText(label).width + 14;
  const boxHeight = 20;
  // 默认贴在选区内部右下角，避免和下方工具条撞位；选区太小再放到外面。
  const inside = selected.w > boxWidth + 16 && selected.h > boxHeight + 16;
  let boxX = inside
    ? selected.x + selected.w - boxWidth - 8
    : selected.x + selected.w - boxWidth;
  let boxY = inside ? selected.y + selected.h - boxHeight - 8 : selected.y + selected.h + 8;
  if (!inside && boxY + boxHeight > height - 4) boxY = selected.y - boxHeight - 8;
  if (boxY < 4) boxY = selected.y + 6;
  boxX = Math.min(Math.max(4, boxX), width - boxWidth - 4);
  ctx.fillStyle = "rgba(0, 0, 0, 0.74)";
  roundRect(ctx, boxX, boxY, boxWidth, boxHeight, 5);
  ctx.fillStyle = "#ffffff";
  ctx.fillText(label, boxX + 7, boxY + boxHeight / 2 + 0.5);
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
