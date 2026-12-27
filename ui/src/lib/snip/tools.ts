/** 工具条元数据：10 种标注 + 颜色 / 线宽 / 字号 + 三档提示。 */

import type { ArrowStyle, ToolKind, WatermarkAnchor } from "./types";

export interface ToolMeta {
  kind: ToolKind;
  label: string;
  /** 裸字母快捷键（键位口径参考 Snipaste，但只保留无冲突的字母）。 */
  key: string;
  /** 24×24 viewBox 的描边路径。 */
  icon: string;
}

export const TOOLS: ToolMeta[] = [
  { kind: "select", label: "选择", key: "v", icon: "M6 4l9 16 2.2-6.2L23 11z" },
  { kind: "rectangle", label: "矩形", key: "r", icon: "M4 6h16v12H4z" },
  { kind: "ellipse", label: "椭圆", key: "o", icon: "M12 6a6 6 0 1 0 0 12 6 6 0 0 0 0-12z" },
  { kind: "arrow", label: "箭头", key: "a", icon: "M5 19 19 5M13 5h6v6" },
  { kind: "line", label: "直线", key: "l", icon: "M5 19 19 5" },
  { kind: "freehand", label: "画笔", key: "f", icon: "M4 15c2-5 4 3 6 0s3-5 5-2 3 2 5-1" },
  { kind: "text", label: "文字", key: "t", icon: "M5 6h14M12 6v12M9 18h6" },
  { kind: "number", label: "序号", key: "n", icon: "M12 6a6 6 0 1 0 0 12 6 6 0 0 0 0-12z M11 10h1.6v5" },
  { kind: "mosaic", label: "马赛克", key: "m", icon: "M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4zM14 14h6v6h-6z" },
  { kind: "blur", label: "模糊", key: "b", icon: "M5 12h14M8 8h8M10 16h4" },
  { kind: "highlight", label: "高亮", key: "h", icon: "M4 18h16M7 14l6-6 4 4-6 6H7z" },
  { kind: "spotlight", label: "聚光", key: "s", icon: "M4 5h16v14H4zM9 9h6v6H9z" },
  { kind: "watermark", label: "水印", key: "w", icon: "M5 6h14M12 6v13M8 19h8" },
  { kind: "magnify", label: "放大", key: "g", icon: "M10 5a5 5 0 1 0 0 10 5 5 0 0 0 0-10zM14 14l5 5M10 8v4M8 10h4" },
  { kind: "bubble", label: "气泡", key: "p", icon: "M4 6h16v10H9l-4 4v-4H4z M7 10h10" },
  { kind: "eraser", label: "擦除", key: "e", icon: "M8 19l-4-4 9-9 5 5-8 8H8z M12 8l5 5" },
  { kind: "crop", label: "裁剪", key: "x", icon: "M7 3v14h14M3 7h14v14" },
  { kind: "pick", label: "取色", key: "c", icon: "M5 19l3-1 9-9-2-2-9 9zM15 5l4 4M14 4l2-2 4 4-2 2z" },
];

export const TOOL_BY_KEY: Record<string, ToolKind> = Object.fromEntries(
  TOOLS.map((tool) => [tool.key, tool.kind]),
);

export const COLORS = [
  "#FF3B30",
  "#FF9500",
  "#FFD60A",
  "#34C759",
  "#0A84FF",
  "#BF5AF2",
  "#FFFFFF",
  "#1C1C1E",
];

export const LINE_WIDTHS = [2, 4, 8];
/** 箭头样式三式（slug 与 core `ArrowStyle` 一致）。 */
export const ARROW_STYLES: { slug: ArrowStyle; label: string }[] = [
  { slug: "standard", label: "经典" },
  { slug: "double", label: "双向" },
  { slug: "filled", label: "实心" },
];
export const FONT_SIZES = [14, 18, 24];
/** 聚光灯羽化三档（点）；0 = 硬边。 */
export const SPOTLIGHT_FEATHERS = [0, 16, 40];
/** 水印透明度三档。 */
export const WATERMARK_OPACITIES = [0.15, 0.3, 0.5];
/** 水印九宫格（行优先），label 给按钮无障碍名。 */
export const WATERMARK_ANCHORS: { anchor: WatermarkAnchor; label: string }[] = [
  { anchor: "topLeft", label: "左上" },
  { anchor: "topCenter", label: "上中" },
  { anchor: "topRight", label: "右上" },
  { anchor: "middleLeft", label: "左中" },
  { anchor: "center", label: "居中" },
  { anchor: "middleRight", label: "右中" },
  { anchor: "bottomLeft", label: "左下" },
  { anchor: "bottomCenter", label: "下中" },
  { anchor: "bottomRight", label: "右下" },
];
/** 水印默认文字（ASCII：合成端只用内置点阵字形，中文会画占位框）。 */
export const DEFAULT_WATERMARK = "Yilan";

/** 三档提示：0 = 图标 + 常驻文字，1 = 仅图标 + 悬停提示，2 = 仅图标。 */
export const HINT_TIERS = 3;
const HINT_KEY = "yilan.snip.toolHintTier";

export function readHintTier(): number {
  try {
    const raw = Number.parseInt(localStorage.getItem(HINT_KEY) ?? "", 10);
    return raw >= 0 && raw < HINT_TIERS ? raw : 0;
  } catch {
    return 0;
  }
}

export function writeHintTier(tier: number): void {
  try {
    localStorage.setItem(HINT_KEY, String(tier));
  } catch {
    // localStorage 不可用（隐私模式）不阻断截图
  }
}

export function nextHintTier(tier: number): number {
  return (tier + 1) % HINT_TIERS;
}

export function toolLabel(kind: ToolKind | null): string {
  if (kind === null) return "移动";
  if (kind === "pick") return "取色";
  return TOOLS.find((tool) => tool.kind === kind)?.label ?? "移动";
}

/** 覆盖层键位提示层显示状态（本地持久，不加设置键；按需显示：默认隐藏，F1 打开/关闭）。 */
const KEY_HINTS_KEY = "yilan.snip.keyHints.v2";

export function parseKeyHintsVisible(raw: string | null): boolean {
  return raw === "1" || raw === "true";
}

export function readKeyHintsVisible(): boolean {
  try {
    return parseKeyHintsVisible(localStorage.getItem(KEY_HINTS_KEY));
  } catch {
    return false;
  }
}

export function writeKeyHintsVisible(visible: boolean): void {
  try {
    localStorage.setItem(KEY_HINTS_KEY, visible ? "1" : "0");
  } catch {
    // localStorage 不可用（隐私模式）不阻断截图
  }
}

/** 当前工具的键位徽标文案（`R 矩形`；无工具 = `移动`）。 */
export function toolKeyLabel(kind: ToolKind | null): string {
  if (kind === null) return "移动";
  const tool = TOOLS.find((item) => item.kind === kind);
  return tool ? `${tool.key.toUpperCase()} ${tool.label}` : toolLabel(kind);
}
