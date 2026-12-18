/** 覆盖层数据类型：与 Rust 侧 `snip::commands::{AnnotationDto, StyleDto}` 对齐。 */

export type ToolKind =
  | "select"
  | "rectangle"
  | "ellipse"
  | "arrow"
  | "line"
  | "freehand"
  | "text"
  | "number"
  | "mosaic"
  | "blur"
  | "highlight"
  | "spotlight"
  | "watermark"
  | "magnify"
  | "bubble"
  | "sticker"
  | "eraser"
  | "pick"
  | "crop";

/** 水印九宫格锚点（与 core `WatermarkAnchor::slug` 同口径）。 */
export type WatermarkAnchor =
  | "topLeft"
  | "topCenter"
  | "topRight"
  | "middleLeft"
  | "center"
  | "middleRight"
  | "bottomLeft"
  | "bottomCenter"
  | "bottomRight";

export type Handle = "nw" | "n" | "ne" | "e" | "se" | "s" | "sw" | "w";

/** 箭头样式（与 core `ArrowStyle::slug` / DTO `arrowStyle` 同口径）。 */
export type ArrowStyle = "standard" | "double" | "filled";

/** 长截图模式（与 core `ScrollMode` 同口径）：自动 / 手动 / 向上。 */
export type ScrollMode = "auto" | "manual" | "up";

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
  /** 字体族（`snip.annotation.fontFamily`；缺省用系统默认栈）。 */
  fontFamily?: string;
  /** 马赛克块边长（像素）。 */
  block: number;
  /** 高斯模糊半径（像素）。 */
  blurRadius: number;
  /** 聚光灯羽化（点）：0 = 硬边。 */
  feather: number;
  /** 水印透明度（0–1）。 */
  opacity: number;
  /** 箭头样式（缺省 `standard`）。 */
  arrowStyle?: ArrowStyle;
  /** 画笔平滑（缺省 false，保持既有直线口径）。 */
  smooth?: boolean;
}

/** 一条标注；坐标是屏本地点（左上原点），合成时减选区原点再乘 scale。 */
export interface Annotation {
  id: number;
  kind: ToolKind;
  start: Point;
  end: Point;
  points: Point[];
  text: string;
  /** 仅贴纸使用：原始 PNG/JPEG 的 data URL（与 Rust DTO `image` 同名）。 */
  image?: string;
  rotation: number;
  style: AnnotationStyle;
  /** 仅水印使用：九宫格锚点（缺省按右下角）。 */
  anchor?: WatermarkAnchor;
  z: number;
}

/** 覆盖层窗口候选：Rust core 已过滤、裁到屏内、转本地点，顺序 = 前后序。 */
export interface WindowView {
  id: number;
  x: number;
  y: number;
  w: number;
  h: number;
  owner: string;
  title: string;
  layer: number;
  /** 整屏 Dock 容器：只在 96pt 贴边带内命中。 */
  dock: boolean;
}

/** 当前命中层：窗口层 / 控件层（Tab 切换）。 */
export type TargetLayer = "window" | "control";

/** 控件层悬停结果：屏本地点、已由后端裁到屏/窗口；role 为 AX 角色（如 AXButton）。 */
export interface ControlView {
  role: string;
  title: string;
  x: number;
  y: number;
  w: number;
  h: number;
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
