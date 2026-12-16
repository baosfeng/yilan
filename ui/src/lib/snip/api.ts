/** 覆盖层 ↔ Rust 的唯一通道（两个命令 + 一个取消）。 */

import { invoke } from "@tauri-apps/api/core";
import type { Annotation, Rect, WindowView } from "./types";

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