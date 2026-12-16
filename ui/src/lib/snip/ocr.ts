/** OCR 结果面板的纯逻辑：像素 → 屏幕本地点换算、隐私候选块级马赛克标注、脱敏文案。 */

import type { Annotation, AnnotationStyle, Rect } from "./types";

export interface OcrPixelRect {
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface OcrBlock {
  text: string;
  confidence: number;
  line: number;
  pixel: OcrPixelRect;
}

export interface OcrCandidate {
  /** phone / email / id_card / bank_card（与 core `Category::as_str` 同口径）。 */
  category: string;
  text: string;
  blockIndex: number;
  pixel: OcrPixelRect;
}

export interface OcrResult {
  width: number;
  height: number;
  text: string;
  blocks: OcrBlock[];
  candidates: OcrCandidate[];
}

export type OcrPhase = "running" | "done" | "error";

/** 结果面板状态：选择固定为发起 OCR 时的选区（面板打开期间画布不可改选区）。 */
export interface OcrState {
  phase: OcrPhase;
  result: OcrResult | null;
  message: string;
  selection: Rect | null;
}

export const OCR_CATEGORY_LABELS: Record<string, string> = {
  phone: "手机号",
  email: "邮箱",
  id_card: "身份证",
  bank_card: "银行卡",
};

export function categoryLabel(category: string): string {
  return OCR_CATEGORY_LABELS[category] ?? category;
}

/** 隐私候选的展示文案：保留头尾可辨识，其余打点（剪贴板 / 日志仍用原文）。 */
export function maskSecret(text: string): string {
  const trimmed = text.trim();
  if (trimmed.length === 0) return "";
  if (trimmed.includes("@")) {
    const [local = "", domain = ""] = trimmed.split("@");
    return `${local.slice(0, 1)}…@${domain}`;
  }
  if (trimmed.length <= 4) return "•".repeat(trimmed.length);
  if (trimmed.length <= 8) return `${trimmed.slice(0, 2)}…${trimmed.slice(-1)}`;
  return `${trimmed.slice(0, 3)}…${trimmed.slice(-2)}`;
}

export function formatConfidence(confidence: number): string {
  const ratio = Number.isFinite(confidence) ? Math.min(1, Math.max(0, confidence)) : 0;
  return `${Math.round(ratio * 100)}%`;
}

/** 压平 PNG 像素矩形 → 覆盖层屏幕本地点矩形（选区原点 + 像素 ÷ scale）。 */
export function pixelRectToLocal(pixel: OcrPixelRect, selection: Rect, scale: number): Rect {
  const ratio = Number.isFinite(scale) && scale > 0 ? scale : 1;
  return {
    x: selection.x + pixel.x / ratio,
    y: selection.y + pixel.y / ratio,
    w: pixel.w / ratio,
    h: pixel.h / ratio,
  };
}

/** 文本块 / 候选在屏幕上的块级框（本地点）。 */
export function blockRect(
  item: { pixel: OcrPixelRect },
  selection: Rect,
  scale: number,
): Rect {
  return pixelRectToLocal(item.pixel, selection, scale);
}

function privacyStyle(block: number): AnnotationStyle {
  return {
    color: "#FF3B30",
    lineWidth: 2,
    filled: false,
    dashed: false,
    fontSize: 16,
    bold: false,
    block,
    blurRadius: 14,
    feather: 24,
    opacity: 0.3,
  };
}

/**
 * 隐私候选 → 块级马赛克标注。**块级框** = 命中文本块的整框（与 core privacy::detect 口径一致），
 * 同一块上多个候选只打一次码；像素框换算为屏幕本地点（选区原点 + 像素 ÷ scale）。
 */
export function privacyMosaicAnnotations(
  candidates: OcrCandidate[],
  selection: Rect,
  scale: number,
  nextId: () => number,
  startZ = 1,
  block = 10,
): Annotation[] {
  const seen = new Set<string>();
  const annotations: Annotation[] = [];
  for (const candidate of candidates) {
    if (candidate.pixel.w <= 0 || candidate.pixel.h <= 0) continue;
    const key = `${candidate.pixel.x}:${candidate.pixel.y}:${candidate.pixel.w}:${candidate.pixel.h}`;
    if (seen.has(key)) continue;
    seen.add(key);
    const rect = pixelRectToLocal(candidate.pixel, selection, scale);
    annotations.push({
      id: nextId(),
      kind: "mosaic",
      start: { x: rect.x, y: rect.y },
      end: { x: rect.x + rect.w, y: rect.y + rect.h },
      points: [],
      text: "",
      rotation: 0,
      style: privacyStyle(block),
      z: startZ + annotations.length,
    });
  }
  return annotations;
}
