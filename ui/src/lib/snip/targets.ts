/** 控件/窗口层级命中与多选纯逻辑（与 core window_hit 镜像；可单测）。 */

import { hitWindow, selectionForWindow } from "./windows.ts";
import type { ControlView, Point, Rect, TargetLayer, WindowView } from "./types";

/** 单次多选最多区域数（与 desktop multi.rs 一致）。 */
export const MAX_MULTI_REGIONS = 20;

/** Tab 切层：窗口 ⇄ 控件。 */
export function toggleLayer(layer: TargetLayer): TargetLayer {
  return layer === "window" ? "control" : "window";
}

const ROLE_LABELS: Record<string, string> = {
  AXButton: "按钮",
  AXLink: "链接",
  AXTextField: "输入框",
  AXTextArea: "文本框",
  AXSearchField: "搜索框",
  AXCheckBox: "复选框",
  AXRadioButton: "单选",
  AXPopUpButton: "下拉",
  AXComboBox: "下拉框",
  AXMenuButton: "菜单按钮",
  AXMenuItem: "菜单项",
  AXMenuBarItem: "菜单栏项",
  AXRow: "行",
  AXCell: "单元格",
  AXOutlineRow: "行",
  AXTab: "标签页",
  AXSlider: "滑块",
};

export function controlRoleLabel(role: string): string {
  return ROLE_LABELS[role] ?? role;
}

export function controlLabel(control: ControlView): string {
  const role = controlRoleLabel(control.role);
  const title = control.title.trim();
  if (!title) return role;
  const short = title.length > 40 ? `${title.slice(0, 40)}…` : title;
  return `${role} · ${short}`;
}

export function rectContains(rect: Rect, point: Point, tolerance = 0): boolean {
  return (
    point.x >= rect.x - tolerance &&
    point.x <= rect.x + rect.w + tolerance &&
    point.y >= rect.y - tolerance &&
    point.y <= rect.y + rect.h + tolerance
  );
}

/** 缓存的 AX 控件是否仍对应指针位置（离开控件框后视为失效，避免展示旧控件）。 */
export function controlAtPoint(control: ControlView | null, point: Point | null): ControlView | null {
  if (!control || !point) return null;
  if (![control.x, control.y, control.w, control.h].every(Number.isFinite)) return null;
  return rectContains(control, point, 1) ? control : null;
}

/** 区域裁到视口内；宽/高 < 1pt 或非有限值返回 null。 */
export function clampRegion(rect: Rect, viewport: { w: number; h: number }): Rect | null {
  if (![rect.x, rect.y, rect.w, rect.h].every(Number.isFinite)) return null;
  const left = Math.max(0, rect.x);
  const top = Math.max(0, rect.y);
  const right = Math.min(viewport.w, rect.x + rect.w);
  const bottom = Math.min(viewport.h, rect.y + rect.h);
  const w = right - left;
  const h = bottom - top;
  if (w < 1 || h < 1) return null;
  return { x: left, y: top, w, h };
}

/** 同一区域（四边差 < 0.5pt）。 */
export function sameRegion(a: Rect, b: Rect): boolean {
  return (
    Math.abs(a.x - b.x) < 0.5 &&
    Math.abs(a.y - b.y) < 0.5 &&
    Math.abs(a.w - b.w) < 0.5 &&
    Math.abs(a.h - b.h) < 0.5
  );
}

/** 累积：裁到视口、重复不追加。 */
export function addRegion(regions: Rect[], rect: Rect, viewport: { w: number; h: number }): Rect[] {
  const region = clampRegion(rect, viewport);
  if (!region) return regions;
  if (regions.some((item) => sameRegion(item, region))) return regions;
  return [...regions, region];
}

/** Shift+click 切换：已有（同区域）移除，否则追加。 */
export function toggleRegion(regions: Rect[], rect: Rect, viewport: { w: number; h: number }): Rect[] {
  const region = clampRegion(rect, viewport);
  if (!region) return regions;
  const index = regions.findIndex((item) => sameRegion(item, region));
  if (index >= 0) return removeRegionAt(regions, index);
  return [...regions, region];
}

export function removeRegionAt(regions: Rect[], index: number): Rect[] {
  return regions.filter((_, position) => position !== index);
}

export function clampRegions(regions: Rect[], viewport: { w: number; h: number }): Rect[] {
  const out: Rect[] = [];
  for (const rect of regions) {
    const region = clampRegion(rect, viewport);
    if (!region) continue;
    if (out.some((item) => sameRegion(item, region))) continue;
    out.push(region);
  }
  return out;
}

export interface TargetPick {
  layer: TargetLayer;
  rect: Rect;
  window: WindowView | null;
  control: ControlView | null;
}

/** 按当前层命中：控件层优先有效控件，否则回退窗口层。 */
export function resolveTarget(
  windows: WindowView[],
  control: ControlView | null,
  point: Point,
  viewport: { w: number; h: number },
  layer: TargetLayer,
): TargetPick | null {
  const window = hitWindow(windows, point, viewport);
  const windowRect = selectionForWindow(window, point, viewport);
  if (layer === "control") {
    const hit = controlAtPoint(control, point);
    if (hit) {
      const rect = clampRegion({ x: hit.x, y: hit.y, w: hit.w, h: hit.h }, viewport);
      if (rect) return { layer: "control", rect, window, control: hit };
    }
  }
  if (!windowRect) return null;
  return { layer: "window", rect: windowRect, window, control: null };
}

/** Shift+click 后区域状态：0 个清空；1 个回到单选；≥2 个进入多选（selection=null）。 */
export function toggleMultiSelection(
  regions: Rect[],
  selection: Rect | null,
  rect: Rect,
  viewport: { w: number; h: number },
): { regions: Rect[]; selection: Rect | null; added: boolean } {
  let seed = regions;
  if (seed.length === 0 && selection) {
    const first = clampRegion(selection, viewport);
    if (first) seed = [first];
  }
  const next = toggleRegion(seed, rect, viewport);
  const added = next.length > seed.length;
  if (next.length >= 2) return { regions: next, selection: null, added };
  return { regions: [], selection: next[0] ?? null, added };
}

export type EscapeAction = "deselect" | "clearMulti" | "cancel";

/** Esc 优先级（快速动作条 / 滚动 / OCR 面板由 Overlay 更早处理）：选中标注 > 多选清空 > 取消。 */
export function escapeAction(input: { selectedId: number | null; multiCount: number }): EscapeAction {
  if (input.selectedId !== null) return "deselect";
  if (input.multiCount > 0) return "clearMulti";
  return "cancel";
}
