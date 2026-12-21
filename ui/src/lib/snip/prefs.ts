/** 截图设置 → 覆盖层 / 工具条 / 标注的纯逻辑：标注初始样式、字族、马赛克块、滚轮调值、OCR 后贴图、工具栏配置。 */

import type { ScrollMode, ToolKind } from "./types";

export type ToolbarPosition = "top" | "bottom" | "left" | "right";

export interface SnipToolbarPrefs {
  showHints: boolean;
  position: ToolbarPosition;
  pinned: boolean;
  actions: string[];
  order: string[];
  hidden: string[];
}

export interface SnipAnnotationPrefs {
  color: string;
  lineWidth: number;
  dashed: boolean;
  fontSize: number;
  bold: boolean;
  fontFamily: string;
  mosaicBlock: number;
  blurRadius: number;
}

export interface SnipUiPrefs {
  annotation: SnipAnnotationPrefs;
  scrollAdjustEnabled: boolean;
  scrollMode: ScrollMode;
  scrollMaxHeight: number;
  ocrPinResult: boolean;
  toolbar: SnipToolbarPrefs;
}

const POSITIONS: ToolbarPosition[] = ["top", "bottom", "left", "right"];
const DEFAULT_COLOR = "#FF3B30";
const HEX_COLOR = /^#[0-9a-fA-F]{6}([0-9a-fA-F]{2})?$/;

/** 与 settings2 默认值一致（Rust `SnipSettings` / `AnnotationSettings` / `ToolbarSettings`）。 */
export const DEFAULT_SNIP_UI_PREFS: SnipUiPrefs = {
  annotation: {
    color: DEFAULT_COLOR,
    lineWidth: 3,
    dashed: false,
    fontSize: 14,
    bold: false,
    fontFamily: "system",
    mosaicBlock: 12,
    blurRadius: 8,
  },
  scrollAdjustEnabled: true,
  scrollMode: "auto",
  scrollMaxHeight: 32768,
  ocrPinResult: false,
  toolbar: { showHints: true, position: "bottom", pinned: false, actions: [], order: [], hidden: [] },
};

const DEFAULT_FONT_STACK = '-apple-system, \"PingFang SC\", sans-serif';
const GENERIC_FAMILIES = new Set([
  "sans-serif",
  "serif",
  "monospace",
  "cursive",
  "fantasy",
  "system-ui",
  "-apple-system",
  "ui-sans-serif",
  "ui-serif",
  "ui-monospace",
]);

/** 设置里的字族 → canvas ctx.font 可用的 font-family：system / 空 → 原默认栈；其它族名加引号并追加兜底。 */
export function fontStack(family?: string): string {
  const raw = (family ?? "").trim();
  if (!raw || raw.toLowerCase() === "system") return DEFAULT_FONT_STACK;
  const parts = raw
    .split(",")
    .map((part) => part.trim().replace(/^["']|["']$/g, ""))
    .filter((part) => part.length > 0)
    .map((part) => (GENERIC_FAMILIES.has(part.toLowerCase()) ? part : '"' + part + '"'));
  if (parts.length === 0) return DEFAULT_FONT_STACK;
  return parts.join(", ") + ", " + DEFAULT_FONT_STACK;
}

function clampNumber(value: unknown, min: number, max: number, fallback: number): number {
  const numeric = Number(value);
  return Number.isFinite(numeric) ? Math.min(max, Math.max(min, numeric)) : fallback;
}

function cleanList(list: unknown): string[] {
  if (!Array.isArray(list)) return [];
  return [...new Set(list.map((item) => String(item).trim()).filter(Boolean))];
}

/** 从 settings_get 的 Settings.snip 取所需字段（与 settings2 的 Normalize 口径一致）。 */
export function prefsFromSnip(snip: {
  annotation?: Partial<{ color: string; lineWidth: number; dashed: boolean; fontSize: number; bold: boolean; fontFamily: string; mosaicBlock: number; blurRadius: number }>;
  scrollAdjustEnabled?: boolean;
  scrollMode?: string;
  scrollMaxHeight?: number;
  ocrPinResult?: boolean;
  toolbar?: Partial<{ showHints: boolean; position: string; pinned: boolean; actions: string[]; order: string[]; hidden: string[] }>;
}): SnipUiPrefs {
  const annotation = snip.annotation ?? {};
  const color = (annotation.color ?? "").trim();
  const family = (annotation.fontFamily ?? "").trim() || "system";
  const positionRaw = (snip.toolbar?.position ?? "").trim() as ToolbarPosition;
  return {
    annotation: {
      color: HEX_COLOR.test(color) ? color : DEFAULT_COLOR,
      lineWidth: clampNumber(annotation.lineWidth, 1, 20, 3),
      dashed: annotation.dashed === true,
      fontSize: clampNumber(annotation.fontSize, 8, 96, 14),
      bold: annotation.bold === true,
      fontFamily: family,
      mosaicBlock: Math.round(clampNumber(annotation.mosaicBlock, 2, 64, 12)),
      blurRadius: clampNumber(annotation.blurRadius, 0, 64, 8),
    },
    scrollAdjustEnabled: snip.scrollAdjustEnabled !== false,
    scrollMode: snip.scrollMode === "manual" || snip.scrollMode === "up" ? snip.scrollMode : "auto",
    scrollMaxHeight: Math.round(clampNumber(snip.scrollMaxHeight, 32768, 400000, 32768)),
    ocrPinResult: snip.ocrPinResult === true,
    toolbar: {
      showHints: snip.toolbar?.showHints !== false,
      position: POSITIONS.includes(positionRaw) ? positionRaw : "bottom",
      pinned: snip.toolbar?.pinned === true,
      actions: cleanList(snip.toolbar?.actions),
      order: cleanList(snip.toolbar?.order),
      hidden: cleanList(snip.toolbar?.hidden),
    },
  };
}

export interface ToolbarTool {
  kind: ToolKind;
}

/**
 * snip.toolbar.actions / order / hidden → 工具条实际渲染顺序：
 * - actions 非空 = 白名单（只显示这些）；空 = 全部可用
 * - hidden = 黑名单（总是不显示）
 * - order = 先按该顺序排，其余保持原顺序；未知动作忽略
 * 三个都为空时与 tools 原顺序完全一致。
 */
export function resolveToolbarTools<T extends ToolbarTool>(toolbar: Partial<SnipToolbarPrefs> | undefined, tools: T[]): T[] {
  const actions = new Set(toolbar?.actions ?? []);
  const hidden = new Set(toolbar?.hidden ?? []);
  const available = tools.filter((tool) => (actions.size === 0 || actions.has(tool.kind)) && !hidden.has(tool.kind));
  const pending = new Map(available.map((tool) => [tool.kind as string, tool]));
  const ordered: T[] = [];
  for (const kind of toolbar?.order ?? []) {
    const hit = pending.get(kind);
    if (hit) {
      ordered.push(hit);
      pending.delete(kind);
    }
  }
  for (const tool of available) {
    if (pending.has(tool.kind)) ordered.push(tool);
  }
  return ordered;
}

/**
 * 设置页「工具条动作与顺序」编辑器的写回值：用户看到的已启用顺序 = actions / order；
 * 一旦手动调整，用显式有序列表统一落盘（actions = order = next，hidden 清空避免双重排除）。
 */
export function toolbarFromOrdered(next: string[]): Pick<SnipToolbarPrefs, "actions" | "order" | "hidden"> {
  const list = cleanList(next);
  return { actions: list, order: list, hidden: [] };
}

/** 滚轮调哪一项：文字 / 序号调字号，其它标注工具调线宽；无数值意义的工具返回 null。 */
export function wheelAdjustField(tool: ToolKind | null): "fontSize" | "lineWidth" | null {
  if (!tool) return null;
  if (tool === "text" || tool === "number" || tool === "bubble") return "fontSize";
  if (tool === "pick" || tool === "crop" || tool === "watermark" || tool === "spotlight" || tool === "select") return null;
  return "lineWidth";
}

export interface WheelStyle {
  lineWidth: number;
  fontSize: number;
}

/**
 * 滚轮一步：scrollDeltaY < 0（向上）增大、> 0 减小；线宽 1–20、字号 8–96（与 Rust Normalize 口径一致）。
 * 返回 null 表示该工具不调数值或 delta 为 0。
 */
export function wheelAdjustedStyle(tool: ToolKind | null, current: WheelStyle, scrollDeltaY: number): WheelStyle | null {
  const field = wheelAdjustField(tool);
  if (!field || !Number.isFinite(scrollDeltaY) || scrollDeltaY === 0) return null;
  const step = scrollDeltaY < 0 ? 1 : -1;
  if (field === "fontSize") {
    return { ...current, fontSize: Math.min(96, Math.max(8, current.fontSize + step)) };
  }
  return { ...current, lineWidth: Math.min(20, Math.max(1, current.lineWidth + step)) };
}
