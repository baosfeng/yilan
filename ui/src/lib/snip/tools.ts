/** 工具条元数据：10 种标注 + 颜色 / 线宽 / 字号 + 三档提示。 */

import type { ToolKind } from "./types";

export interface ToolMeta {
  kind: ToolKind;
  label: string;
  /** 裸字母快捷键（键位口径参考 Snipaste，但只保留无冲突的字母）。 */
  key: string;
  /** 24×24 viewBox 的描边路径。 */
  icon: string;
}

export const TOOLS: ToolMeta[] = [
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
export const FONT_SIZES = [14, 18, 24];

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
  return TOOLS.find((tool) => tool.kind === kind)?.label ?? "移动";
}