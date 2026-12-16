/** 覆盖层 ↔ Rust 的唯一通道（两个命令 + 一个取消）。 */

import { invoke } from "@tauri-apps/api/core";
import type { Annotation, Rect, WindowView } from "./types";
import type { OcrResult } from "./ocr";

export interface CommitResult {
  path: string;
  pixelW: number;
  pixelH: number;
  scale: number;
  bytes: number;
  annotations: number;
}

/** 覆盖层启动载荷：整屏底图（data URL）+ 该屏窗口候选。 */
export interface OverlayBackdrop {
  image: string;
  windows: WindowView[];
}

export function fetchBackdrop(
  sessionId: string,
  displayId: number,
): Promise<OverlayBackdrop> {
  return invoke<OverlayBackdrop>("snip_overlay_backdrop", { sessionId, displayId });
}

/** 确认：cropPngBase64 是前端按 scale 压平的选区 PNG（含标注）。 */
export function commitSnip(payload: {
  sessionId: string;
  displayId: number;
  rect: Rect;
  annotations: Annotation[];
  cropPngBase64: string | null;
}): Promise<CommitResult> {
  return invoke<CommitResult>("snip_commit", payload);
}

/** 取色后写剪贴板（Rust write_text，覆盖层保持打开）。 */
export function copyOverlayText(text: string): Promise<void> {
  return invoke<void>("snip_overlay_copy_text", { text });
}

/** 滚动截图结果：段落数 / 输出尺寸 / 停止原因与文案。 */
export interface ScrollCaptureResult {
  segments: number;
  pixelW: number;
  pixelH: number;
  heightPt: number;
  path: string;
  bytes: number;
  /** no_scroll / no_change / jump / too_small / full / cancelled。 */
  reason: string;
  message: string;
  log: string[];
}

/**
 * 滚动截图：后端逐段抓取 + 自动发滚轮 + 拼接后落盘并复制。
 * 调用前覆盖层必须已清空内容（否则会把自身截进去）。
 */
export function scrollCapture(payload: {
  sessionId: string;
  displayId: number;
  rect: Rect;
}): Promise<ScrollCaptureResult> {
  return invoke<ScrollCaptureResult>("snip_scroll_capture", payload);
}

/** Esc：请求停止滚动截图（保留已抓到的段）。 */
export function scrollStop(): Promise<boolean> {
  return invoke<boolean>("snip_scroll_stop");
}

/** 取消：Rust 侧会关掉全部屏的覆盖层。 */
export function cancelSnip(sessionId: string): Promise<boolean> {
  return invoke<boolean>("snip_cancel", { sessionId });
}

/** 覆盖层 ⌘O / OCR 热键：对选区（或整屏）跑本地 Vision；返回块列表 + 隐私候选。 */
export function ocrRegion(payload: {
  sessionId: string;
  displayId: number;
  rect: Rect;
  annotations: Annotation[];
  cropPngBase64: string | null;
}): Promise<OcrResult> {
  return invoke<OcrResult>("snip_ocr", payload);
}

/** OCR 结果面板「贴图结果」：压平当前选区并按原位贴到屏幕上。 */
export function pinFromSelection(payload: {
  sessionId: string;
  displayId: number;
  rect: Rect;
  annotations: Annotation[];
  cropPngBase64: string | null;
  sourceText: string | null;
}): Promise<number> {
  return invoke<number>("snip_pin_from_selection", payload);
}

/** 上传（M11.7）：选区压平后落盘 → upload.json 脚本 → 按 format 写剪贴板。 */
export interface UploadOutcome {
  url: string | null;
  copied: string;
  format: string;
  path: string;
}

export function uploadSelection(payload: {
  sessionId: string;
  displayId: number;
  rect: Rect;
  annotations: Annotation[];
  cropPngBase64: string | null;
  format?: string | null;
}): Promise<UploadOutcome> {
  return invoke<UploadOutcome>("snip_upload", {
    path: null,
    format: payload.format ?? null,
    sessionId: payload.sessionId,
    displayId: payload.displayId,
    rect: payload.rect,
    annotations: payload.annotations,
    cropPngBase64: payload.cropPngBase64,
  });
}

/** 贴图内再标注（M11.6）：取贴图当前位图（data URL）与像素/点比例。 */
export interface PinEditBackdrop {
  image: string;
  width: number;
  height: number;
  scale: number;
}

export function fetchPinEditBackdrop(id: number): Promise<PinEditBackdrop> {
  return invoke<PinEditBackdrop>("snip_pin_edit", {
    id,
    action: "backdrop",
    pngBase64: null,
  });
}

/** 把压平后的标注结果写回贴图并关闭再标注窗。 */
export function commitPinEdit(id: number, pngBase64: string): Promise<unknown> {
  return invoke("snip_pin_edit", { id, action: "commit", pngBase64 });
}

/** 取消贴图再标注：恢复贴图显示并关闭再标注窗。 */
export function cancelPinEdit(id: number): Promise<unknown> {
  return invoke("snip_pin_edit", { id, action: "cancel", pngBase64: null });
}
