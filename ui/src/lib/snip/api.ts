/** 覆盖层 ↔ Rust 的唯一通道（两个命令 + 一个取消）。 */

import { invoke } from "@tauri-apps/api/core";
import type { Annotation, ControlView, Point, Rect, WindowView } from "./types";
import type { OcrOptions, OcrResult } from "./ocr";
import type { CombineLayout } from "./outputTools";

export type { CombineLayout };

export interface CommitResult {
  path: string;
  pixelW: number;
  pixelH: number;
  scale: number;
  bytes: number;
  annotations: number;
  /** M16.1：是否落盘；仅复制且未开启 autoSaveAfterCopy 时为 false（旧后端缺省按 true 读）。 */
  saved?: boolean;
  /** M16.4：后端是否保留覆盖层等待快速动作条（showQuickActions=true 且已落盘）。旧后端缺省 undefined。 */
  quickActions?: boolean;
}

/** 覆盖层启动载荷：整屏底图（data URL）+ 该屏窗口候选。 */
export interface OverlayBackdrop {
  image: string;
  windows: WindowView[];
}

/** 启动截图会话：`delayMs` > 0 时先挂倒计时 HUD（后端同时收起主面板），到点抓屏进覆盖层。 */
export function beginSnip(delayMs: number, mode = "region"): Promise<unknown> {
  return invoke("snip_begin", { delayMs, mode });
}

export function fetchBackdrop(
  sessionId: string,
  displayId: number,
): Promise<OverlayBackdrop> {
  return invoke<OverlayBackdrop>("snip_overlay_backdrop", { sessionId, displayId });
}

// ---- M16.4：控件级命中 / 多选区拼合 / 权限 ----

export interface SnipPermissionStatus {
  screen_recording: boolean;
  /** 辅助功能权限：未授权时控件层回退窗口层。
   *  旧后端没有该字段，按 false 读。 */
  accessibility: boolean;
}

export function fetchSnipPermission(): Promise<SnipPermissionStatus> {
  return invoke<SnipPermissionStatus>("snip_permission_status");
}

/** 控件层悬停：后端探测 AX 控件；无权限 / 失败 / 回退窗口层返回 null。 */
export function fetchControlAt(payload: {
  sessionId: string;
  displayId: number;
  point: Point;
}): Promise<ControlView | null> {
  return invoke<ControlView | null>("snip_control_at", payload);
}

export interface MultiCaptureResult {
  path: string;
  pixelW: number;
  pixelH: number;
  scale: number;
  bytes: number;
  regions: number;
  gapPx: number;
  saved: boolean;
}

/** 多选区（≥2）竖向拼合抓取：后端关覆盖层 → 逐块抓屏 → 拼合 → 保存/复制/历史。 */
export function captureRegions(payload: {
  sessionId: string;
  displayId: number;
  regions: Rect[];
}): Promise<MultiCaptureResult> {
  return invoke<MultiCaptureResult>("snip_capture_regions", payload);
}

/** 确认：cropPngBase64 是前端按 scale 压平的选区 PNG（含标注）。 */
export function commitSnip(payload: {
  sessionId: string;
  displayId: number;
  rect: Rect;
  annotations: Annotation[];
  cropPngBase64: string | null;
  /** 覆盖层可选更佳输出预设（缺省走设置 snip.outputPreset）。 */
  preset?: string | null;
  /** M16.1：仅复制（不落盘的口径由 snip.autoSaveAfterCopy 决定）；缺省 false = 默认确认。 */
  copyOnly?: boolean | null;
  /** M24 D8：⌘⇧S 另存为 —— 覆盖快速保存目录，保存到所选目录。 */
  saveAsDir?: string | null;
}): Promise<CommitResult> {
  return invoke<CommitResult>("snip_commit", payload);
}

/** M24 D8：另存为时选择保存位置（系统目录选择器；取消返回 null，不产生文件）。 */
export function pickSaveDirectory(): Promise<string | null> {
  return invoke<string | null>("snip_pick_save_directory");
}

// ---- M11.5 历史 & 输出预设 ----

/** 历史列表中的一条（与 core SnipHistoryEntry 同构 + 存在性/缩略图）。 */
export interface HistoryView {
  id: string;
  createdAt: number;
  width: number;
  height: number;
  pixelWidth: number;
  pixelHeight: number;
  originalPath: string;
  outputPath: string;
  thumbnailPath: string;
  sidecarPath: string;
  selection: Rect;
  crop: Rect;
  scale: number;
  displayId: number;
  mode: string;
  format: string;
  preset: string;
  annotationCount: number;
  exists: boolean;
  originalExists: boolean;
  sidecarExists: boolean;
  thumb: string | null;
}

export interface HistoryListResult {
  entries: HistoryView[];
  total: number;
  limit: number;
  dir: string;
}

export interface HistoryReopenResult {
  sessionId: string;
  id: string;
  width: number;
  height: number;
  scale: number;
}

export interface HistoryBackdrop {
  image: string;
  annotations: Annotation[];
  selection: Rect;
  scale: number;
  width: number;
  height: number;
  mode: string;
}

export interface HistoryCommitResult extends CommitResult {
  historyId: string;
}

export function listSnipHistory(): Promise<HistoryListResult> {
  return invoke<HistoryListResult>("snip_history_list");
}

/** 从历史重开：后端建历史编辑覆盖层窗，恢复原图 + 当时标注。 */
export function reopenSnipHistory(id: string): Promise<HistoryReopenResult> {
  return invoke<HistoryReopenResult>("snip_history_reopen", { id });
}

export function fetchHistoryBackdrop(sessionId: string): Promise<HistoryBackdrop> {
  return invoke<HistoryBackdrop>("snip_history_backdrop", { sessionId });
}

export function commitHistoryEdit(payload: {
  sessionId: string;
  annotations: Annotation[];
  cropPngBase64: string | null;
}): Promise<HistoryCommitResult> {
  return invoke<HistoryCommitResult>("snip_history_commit", payload);
}

export function cancelHistoryEdit(sessionId: string): Promise<boolean> {
  return invoke<boolean>("snip_history_cancel", { sessionId });
}

export function removeSnipHistory(id: string): Promise<boolean> {
  return invoke<boolean>("snip_history_remove", { id });
}

export function copySnipHistory(id: string): Promise<boolean> {
  return invoke<boolean>("snip_history_copy", { id });
}

export function revealSnipHistory(id: string): Promise<boolean> {
  return invoke<boolean>("snip_history_reveal", { id });
}

/** M16.4：合并 / 旋转缩放另存后的新历史条目。 */
export interface HistoryOutputResult {
  historyId: string;
  path: string;
  pixelW: number;
  pixelH: number;
  bytes: number;
  scale: number;
  mode: string;
}

/** 多图合并（顺序即排版顺序）→ 另存为新历史条目，不覆盖原图。 */
export function combineSnipHistory(
  ids: string[],
  layout: CombineLayout,
  gap?: number,
  background?: string,
): Promise<HistoryOutputResult> {
  return invoke<HistoryOutputResult>("snip_combine_history", {
    ids,
    layout,
    gap: gap ?? null,
    background: background ?? null,
  });
}

/** 旋转（90 的整数倍）/ 缩放（10–400%）→ 另存为新历史条目，不覆盖原图。 */
export function transformSnipHistory(
  id: string,
  rotate?: number,
  scalePercent?: number,
): Promise<HistoryOutputResult> {
  return invoke<HistoryOutputResult>("snip_transform_history", {
    id,
    rotate: rotate ?? null,
    scalePercent: scalePercent ?? null,
  });
}

export interface OutputPresetOption {
  slug: string;
  label: string;
  description: string;
}

export interface OutputOptions {
  presets: OutputPresetOption[];
  defaultPreset: string;
  background: string;
}

export function fetchOutputOptions(): Promise<OutputOptions> {
  return invoke<OutputOptions>("snip_output_options");
}

// ---- 贴图管理（M14.3 复用现有 snip_pin_list / snip_pin_action） ----

/// M16.2 贴图内容来源（与后端 `PinContent` 同构；旧后端缺省按 image 读）。
export type PinContent =
  | { kind: "image" }
  | { kind: "text"; text: string }
  | { kind: "file"; path: string }
  | { kind: "color"; hex: string };

export interface PinView {
  id: number;
  x: number;
  y: number;
  w: number;
  h: number;
  scale: number;
  alpha: number;
  group: string | null;
  clickThrough: boolean;
  rotated: number;
  hidden: boolean;
  /// M16.2：内容类型；旧后端无此字段时按 image。
  content?: PinContent;
}

export function listPins(): Promise<PinView[]> {
  return invoke<PinView[]>("snip_pin_list");
}

/** 贴图动作：close / destroy / reset / focus / edit / clickThrough / normal / groupHide / groupShow。 */
export function pinAction(id: number, action: string, group?: string | null): Promise<boolean> {
  return invoke<boolean>("snip_pin_action", { id, action, group: group ?? null });
}

export function hideAllPins(): Promise<boolean> {
  return invoke<boolean>("snip_pin_hide_all");
}

export function restorePins(): Promise<boolean> {
  return invoke<boolean>("snip_pin_restore");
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
  /** 三态退出：success / partial / failed（覆盖层状态条上色）。 */
  status?: "success" | "partial" | "failed";
  /** 拼接后的像素高度。 */
  stitchedHeight?: number;
  /** 本次滚动模式：auto / manual / up。 */
  mode?: "auto" | "manual" | "up";
  maxHeight?: number;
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

/** 手动模式 Enter：完成并保存已拼段（status=success）。 */
export function scrollFinish(): Promise<boolean> {
  return invoke<boolean>("snip_scroll_finish");
}

/** 取消：Rust 侧会关掉全部屏的覆盖层。 */
export function cancelSnip(sessionId: string): Promise<boolean> {
  return invoke<boolean>("snip_cancel", { sessionId });
}

// ---- M16.4：提交后快速动作 ----

/** 用默认程序打开落盘的截图文件。 */
export function openSnipFile(path: string): Promise<void> {
  return invoke<void>("snip_open_file", { path });
}

/** 在 Finder 中显示落盘的截图文件。 */
export function revealSnipPath(path: string): Promise<void> {
  return invoke<void>("snip_reveal_path", { path });
}

/** 复制截图文件路径文本（普通剪贴板写入，不写截图历史）。 */
export function copySnipPath(path: string): Promise<void> {
  return invoke<void>("snip_copy_path", { path });
}

/** 用配置的 App 打开落盘截图；app 缺省时后端读 snip.afterCapture.openWith。 */
export function openSnipWith(path: string, app?: string | null): Promise<void> {
  return invoke<void>("snip_open_with", { path, app: app ?? null });
}

/** 覆盖层 ⌘O / OCR 热键：对选区（或整屏）跑本地 Vision；返回块列表 + 隐私候选。 */
export function ocrRegion(payload: {
  sessionId: string;
  displayId: number;
  rect: Rect;
  annotations: Annotation[];
  cropPngBase64: string | null;
  /** M16.4：可选识别选项；缺省 = 旧行为（默认语言 / 1x / 非单行）。 */
  options?: OcrOptions;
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

// ---- M21 屏幕浮层窗口（截图历史 / 贴图管理） ----

export type SnipSheetKind = "history" | "pin-manager";

/** 打开（或聚焦）截图历史 / 贴图管理浮层窗口。 */
export function openSnipSheet(kind: SnipSheetKind): Promise<void> {
  return invoke<void>("snip_sheet_open", { kind });
}

/** 关闭浮层窗口。 */
export function closeSnipSheet(kind: SnipSheetKind): Promise<void> {
  return invoke<void>("snip_sheet_close", { kind });
}
