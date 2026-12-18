/** M16.4 输出工具纯逻辑：多选顺序、参数校验、合并 / 变换尺寸预览（与 core 同公式）。 */

export type CombineLayout = "vertical" | "horizontal" | "grid2";

export const COMBINE_LAYOUTS: { slug: CombineLayout; label: string }[] = [
  { slug: "vertical", label: "竖排" },
  { slug: "horizontal", label: "横排" },
  { slug: "grid2", label: "2 列" },
];

export const COMBINE_GAP_DEFAULT = 16;
export const COMBINE_GAP_MAX = 200;
export const COMBINE_MAX_IMAGES = 12;
export const MAX_CANVAS_SIDE = 32768;
export const MAX_CANVAS_PIXELS = 128_000_000;
export const SCALE_PERCENT_MIN = 10;
export const SCALE_PERCENT_MAX = 400;
export const SCALE_PERCENT_DEFAULT = 100;

export type Built<T> = { ok: true; value: T } | { ok: false; error: string };

export interface CombineRequest {
  ids: string[];
  layout: CombineLayout;
  gap: number;
  background: string | null;
}

export interface PlanSize {
  width: number;
  height: number;
}

/** 勾选 / 取消：结果始终按历史列表顺序排列（合并排版顺序）。 */
export function toggleSelection(orderedIds: string[], selected: string[], id: string): string[] {
  const set = new Set(selected);
  if (set.has(id)) set.delete(id);
  else set.add(id);
  return orderedIds.filter((item) => set.has(item));
}

export function isHexColor(text: string): boolean {
  return /^#[0-9a-fA-F]{6}$/.test(text);
}

function gapError(): string {
  return `间距需为 0–${COMBINE_GAP_MAX} 的整数（px）`;
}

function scaleError(): string {
  return `缩放比例需为 ${SCALE_PERCENT_MIN}–${SCALE_PERCENT_MAX} 的整数（%）`;
}

export function buildCombineRequest(
  selectedIds: string[],
  layout: string,
  gapText: string,
  backgroundText: string,
): Built<CombineRequest> {
  if (selectedIds.length < 2) return { ok: false, error: "至少选择两张截图进行合并" };
  if (selectedIds.length > COMBINE_MAX_IMAGES) {
    return { ok: false, error: `一次最多合并 ${COMBINE_MAX_IMAGES} 张截图` };
  }
  const found = COMBINE_LAYOUTS.find((item) => item.slug === layout);
  if (!found) return { ok: false, error: "请选择合并布局" };
  const gapRaw = gapText.trim();
  let gap = COMBINE_GAP_DEFAULT;
  if (gapRaw !== "") {
    if (!/^\d+$/.test(gapRaw)) return { ok: false, error: gapError() };
    gap = Number(gapRaw);
    if (gap > COMBINE_GAP_MAX) return { ok: false, error: gapError() };
  }
  const bgRaw = backgroundText.trim();
  if (bgRaw !== "" && !isHexColor(bgRaw)) {
    return { ok: false, error: "背景色需为 #RRGGBB 格式（留空沿用设置）" };
  }
  return {
    ok: true,
    value: {
      ids: [...selectedIds],
      layout: found.slug,
      gap,
      background: bgRaw === "" ? null : bgRaw.toUpperCase(),
    },
  };
}

export function normalizeRotate(degrees: number): Built<number> {
  if (!Number.isInteger(degrees) || degrees % 90 !== 0) {
    return { ok: false, error: "旋转角度仅支持 90° 的整数倍" };
  }
  return { ok: true, value: ((degrees % 360) + 360) % 360 };
}

export function buildRotateRequest(degrees: number = 90): Built<number> {
  const normalized = normalizeRotate(degrees);
  if (!normalized.ok) return normalized;
  if (normalized.value === 0) return { ok: false, error: "旋转角度不能为 0°" };
  return normalized;
}

export function buildScaleRequest(text: string): Built<number> {
  const raw = text.trim();
  if (!/^\d+$/.test(raw)) return { ok: false, error: scaleError() };
  const value = Number(raw);
  if (value < SCALE_PERCENT_MIN || value > SCALE_PERCENT_MAX) return { ok: false, error: scaleError() };
  if (value === SCALE_PERCENT_DEFAULT) return { ok: false, error: "缩放比例不能为 100%（无变化）" };
  return { ok: true, value };
}

/** 合并画布预览（与 core plan 同公式）；只算宽高，不关心落点。 */
export function combinePlan(
  sizes: { w: number; h: number }[],
  layout: CombineLayout,
  gap: number,
): Built<PlanSize> {
  if (sizes.length < 2) return { ok: false, error: "至少选择两张截图进行合并" };
  if (sizes.length > COMBINE_MAX_IMAGES) {
    return { ok: false, error: `一次最多合并 ${COMBINE_MAX_IMAGES} 张截图` };
  }
  if (sizes.some((item) => !(item.w > 0) || !(item.h > 0))) {
    return { ok: false, error: "图像尺寸无效" };
  }
  const safeGap = Math.min(COMBINE_GAP_MAX, Math.max(0, Math.round(gap) || 0));
  let width: number;
  let height: number;
  if (layout === "vertical") {
    width = Math.max(...sizes.map((item) => item.w));
    height = sizes.reduce((sum, item) => sum + item.h, 0) + safeGap * (sizes.length - 1);
  } else if (layout === "horizontal") {
    width = sizes.reduce((sum, item) => sum + item.w, 0) + safeGap * (sizes.length - 1);
    height = Math.max(...sizes.map((item) => item.h));
  } else if (layout === "grid2") {
    const rows = Math.ceil(sizes.length / 2);
    const col0 = Math.max(...sizes.filter((_, index) => index % 2 === 0).map((item) => item.w));
    const col1 = Math.max(...sizes.filter((_, index) => index % 2 === 1).map((item) => item.w));
    let heightSum = 0;
    for (let row = 0; row < rows; row += 1) {
      heightSum += Math.max(...sizes.slice(row * 2, row * 2 + 2).map((item) => item.h));
    }
    width = col0 + safeGap + col1;
    height = heightSum + safeGap * (rows - 1);
  } else {
    return { ok: false, error: "请选择合并布局" };
  }
  if (width > MAX_CANVAS_SIDE || height > MAX_CANVAS_SIDE || width * height > MAX_CANVAS_PIXELS) {
    return { ok: false, error: `合并后图像过大：${width} × ${height} px` };
  }
  return { ok: true, value: { width, height } };
}

/** 旋转 + 缩放后的输出尺寸（与 core plan_transform 同公式：先交换宽高再四舍五入）。 */
export function transformPlan(w: number, h: number, rotate: number, scalePercent: number): Built<PlanSize> {
  const normalized = normalizeRotate(rotate);
  if (!normalized.ok) return normalized;
  if (!(w > 0) || !(h > 0)) return { ok: false, error: "图像尺寸无效" };
  const pct = Math.min(SCALE_PERCENT_MAX, Math.max(SCALE_PERCENT_MIN, Math.round(scalePercent) || SCALE_PERCENT_MIN));
  const swap = normalized.value === 90 || normalized.value === 270;
  const rw = swap ? h : w;
  const rh = swap ? w : h;
  const width = Math.max(1, Math.floor((rw * pct + 50) / 100));
  const height = Math.max(1, Math.floor((rh * pct + 50) / 100));
  if (width > MAX_CANVAS_SIDE || height > MAX_CANVAS_SIDE || width * height > MAX_CANVAS_PIXELS) {
    return { ok: false, error: `变换后图像过大：${width} × ${height} px` };
  }
  return { ok: true, value: { width, height } };
}
