/** 覆盖层 ↔ Rust 的唯一通道（两个命令 + 一个取消）。 */

import { invoke } from "@tauri-apps/api/core";
import type { Annotation, Rect } from "./types";

export interface CommitResult {
  path: string;
  pixelW: number;
  pixelH: number;
  scale: number;
  bytes: number;
  annotations: number;
}

/** 该屏整屏截图（data URL），覆盖层底图。 */
export function fetchBackdrop(sessionId: string, displayId: number): Promise<string> {
  return invoke<string>("snip_overlay_backdrop", { sessionId, displayId });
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

/** 取消：Rust 侧会关掉全部屏的覆盖层。 */
export function cancelSnip(sessionId: string): Promise<boolean> {
  return invoke<boolean>("snip_cancel", { sessionId });
}