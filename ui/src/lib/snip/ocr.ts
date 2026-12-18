/** OCR 结果面板的纯逻辑：像素 → 屏幕本地点换算、隐私候选块级马赛克标注、脱敏文案、
 * 单次选项与连续识别状态机（M16.4）。 */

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

/** 条码 / 二维码结果：payload 原样复制（可能是 URL，也可能是任意文本）。 */
export interface OcrBarcode {
  payload: string;
  symbology: string;
}

export interface OcrResult {
  width: number;
  height: number;
  text: string;
  blocks: OcrBlock[];
  candidates: OcrCandidate[];
  /** 旧 mock / 桩没有该字段时按空列表处理。 */
  barcodes?: OcrBarcode[];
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

// ---------------------------------------------------------------------------
// M16.4：单次选项（单行 / 倍率）与连续识别状态机（会话级，不落设置键）
// ---------------------------------------------------------------------------

export interface OcrOptions {
  languages?: string[];
  scale?: 1 | 2;
  singleLine?: boolean;
}

/** 面板里的会话选项：默认 1x、非单行（与旧行为一致）。 */
export interface OcrUiOptions {
  scale: 1 | 2;
  singleLine: boolean;
}

export interface OcrHistoryItem {
  id: number;
  result: OcrResult;
  selection: Rect;
  message: string;
}

export type OcrFlowPhase = "idle" | "running" | "done" | "error";

/** 面板 + 连续识别的完整状态（open=false 时其余字段无意义）。 */
export interface OcrFlowState {
  open: boolean;
  /** 每次 start 递增；异步结果按它认领，过期/关闭后的响应被丢弃。 */
  runId: number;
  phase: OcrFlowPhase;
  result: OcrResult | null;
  message: string;
  selection: Rect | null;
  /** 最近 N 次成功结果（含当前），按时间正序，末尾最新。 */
  history: OcrHistoryItem[];
  /** 连续识别：完成后自动进入待重选态（画布解锁）。 */
  continuous: boolean;
  /** 画布解锁、等待拖选新区域。 */
  reselect: boolean;
  options: OcrUiOptions;
}

export const OCR_HISTORY_LIMIT = 8;

export function ocrFlowInitial(): OcrFlowState {
  return {
    open: false,
    runId: 0,
    phase: "idle",
    result: null,
    message: "",
    selection: null,
    history: [],
    continuous: false,
    reselect: false,
    options: { scale: 1, singleLine: false },
  };
}

export type OcrFlowEvent =
  | { type: "start"; selection: Rect }
  | { type: "finish"; runId: number; result: OcrResult; message: string }
  | { type: "fail"; runId: number; message: string }
  | { type: "setOptions"; patch: Partial<OcrUiOptions> }
  | { type: "toggleContinuous" }
  | { type: "reselect" }
  | { type: "cancelReselect" }
  | { type: "close" };

/** 状态机：纯函数，不触碰网络/画布；Overlay 只负责派发事件。 */
export function ocrFlowReduce(state: OcrFlowState, event: OcrFlowEvent): OcrFlowState {
  switch (event.type) {
    case "start": {
      if (state.open && state.phase === "running") return state;
      return {
        ...state,
        open: true,
        runId: state.runId + 1,
        phase: "running",
        result: null,
        message: "",
        selection: event.selection,
        reselect: false,
      };
    }
    case "finish": {
      if (!state.open || state.phase !== "running" || event.runId !== state.runId) return state;
      if (!state.selection) return state;
      const item: OcrHistoryItem = {
        id: state.runId,
        result: event.result,
        selection: state.selection,
        message: event.message,
      };
      const history = [...state.history, item].slice(-OCR_HISTORY_LIMIT);
      return {
        ...state,
        phase: "done",
        result: event.result,
        message: event.message,
        history,
        reselect: state.continuous,
      };
    }
    case "fail": {
      if (!state.open || state.phase !== "running" || event.runId !== state.runId) return state;
      return { ...state, phase: "error", result: null, message: event.message, reselect: false };
    }
    case "setOptions": {
      const scale =
        event.patch.scale === 1 || event.patch.scale === 2 ? event.patch.scale : state.options.scale;
      const singleLine = event.patch.singleLine ?? state.options.singleLine;
      if (scale === state.options.scale && singleLine === state.options.singleLine) return state;
      return { ...state, options: { scale, singleLine } };
    }
    case "toggleContinuous": {
      const continuous = !state.continuous;
      const next = { ...state, continuous };
      if (!state.open || state.phase !== "done") return next;
      return { ...next, reselect: continuous };
    }
    case "reselect": {
      if (!state.open || state.phase === "running") return state;
      return { ...state, reselect: true };
    }
    case "cancelReselect": {
      if (!state.open || !state.reselect) return state;
      return { ...state, reselect: false };
    }
    case "close": {
      // 选项 / 连续开关是 overlay 会话级偏好：关面板保留，结果与历史清空。
      return {
        ...ocrFlowInitial(),
        runId: state.runId,
        continuous: state.continuous,
        options: state.options,
      };
    }
  }
}

/** 发请求时带的选项：scale 1|2 + singleLine（languages 本轮 UI 不传）。 */
export function requestOptions(state: OcrFlowState): OcrOptions {
  return { scale: state.options.scale, singleLine: state.options.singleLine };
}

/** 条码结果读取：旧结果缺字段按空列表。 */
export function resultBarcodes(result: OcrResult | null): OcrBarcode[] {
  return result?.barcodes ?? [];
}

/** Vision symbology 常量 → 短标签（VNBarcodeSymbologyQR → QR）；未知原样返回。 */
export function symbologyLabel(symbology: string): string {
  const short = symbology.replace(/^VNBarcodeSymbology/, "").trim();
  return short || "条码";
}
