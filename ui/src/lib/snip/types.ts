/** 覆盖层数据类型：与 Rust 侧 `snip::commands::{AnnotationDto, StyleDto}` 对齐。 */

export type ToolKind =
  | "rectangle"
  | "ellipse"
  | "arrow"
  | "line"
  | "freehand"
  | "text"
  | "number"
  | "mosaic"
  | "blur"
  | "highlight";

export type Handle = "nw" | "n" | "ne" | "e" | "se" | "s" | "sw" | "w";

export interface Point {
  x: number;
  y: number;
}

export interface Rect {
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface AnnotationStyle {
  /** `#RRGGBB`（与 core `Rgba::hex` 同口径）。 */
  color: string;
  lineWidth: number;
  filled: boolean;
  dashed: boolean;
  fontSize: number;
  bold: boolean;
  /** 马赛克块边长（像素）。 */
  block: number;
  /** 高斯模糊半径（像素）。 */
  blurRadius: number;
}

/** 一条标注；坐标是屏本地点（左上原点），合成时减选区原点再乘 scale。 */
export interface Annotation {
  id: number;
  kind: ToolKind;
  start: Point;
  end: Point;
  points: Point[];
  text: string;
  rotation: number;
  style: AnnotationStyle;
  z: number;
}

/** 覆盖层窗口 URL 参数（Rust `overlay.rs` 拼的）。 */
export interface OverlayParams {
  sessionId: string;
  displayId: number;
  /** 抓屏像素 ÷ 屏幕点，用于尺寸标签与压平导出。 */
  scale: number;
}

export function parseOverlayParams(search: string): OverlayParams | null {
  const params = new URLSearchParams(search);
  const sessionId = params.get("overlay");
  const displayId = Number(params.get("display"));
  if (!sessionId || !Number.isFinite(displayId)) return null;
  const scale = Number(params.get("scale"));
  return {
    sessionId,
    displayId,
    scale: Number.isFinite(scale) && scale > 0 ? scale : 1,
  };
}