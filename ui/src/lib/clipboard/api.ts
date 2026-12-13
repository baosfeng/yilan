/// 剪贴板命令边界：页面只调这一层；DEV 下转发给内存 mock，Tauri 里走 invoke。
import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { isMockMode } from "../mock";
import type {
  ClipItem,
  ClipPasteResult,
  ClipSettings,
  ClipStack,
  ClipStatus,
  ClipboardPort,
} from "./types";

async function mock(): Promise<ClipboardPort> {
  return (await import("./mock")).mockClipboard;
}

export async function clipboardList(kind = "all", limit = 200, offset = 0) {
  if (isMockMode) return (await mock()).list(kind, limit, offset);
  return invoke<ClipItem[]>("clipboard_list", { kind, limit, offset });
}

export async function clipboardSearch(query: string, kind = "all", limit = 100) {
  if (isMockMode) return (await mock()).search(query, kind, limit);
  return invoke<ClipItem[]>("clipboard_search", { query, kind, limit });
}

export async function clipboardDelete(id: string) {
  if (isMockMode) return (await mock()).remove(id);
  return invoke<boolean>("clipboard_delete", { id });
}

export async function clipboardSetPinned(id: string, pinned: boolean) {
  if (isMockMode) return (await mock()).setPinned(id, pinned);
  return invoke<ClipItem | null>("clipboard_set_pinned", { id, pinned });
}

export async function clipboardStackList() {
  if (isMockMode) return (await mock()).stackList();
  return invoke<ClipStack>("clipboard_stack_list");
}

export async function clipboardStackPush(id: string) {
  if (isMockMode) return (await mock()).stackPush(id);
  return invoke<ClipStack>("clipboard_stack_push", { id });
}

export async function clipboardStackClear() {
  if (isMockMode) return (await mock()).stackClear();
  return invoke<ClipStack>("clipboard_stack_clear");
}

export async function clipboardPaste(id: string, mode: "paste" | "copy") {
  if (isMockMode) return (await mock()).paste(id, mode);
  /// plain_text 是契约里的可选参数，UI 暂不暴露纯文本粘贴，缺省不传。
  return invoke<ClipPasteResult>("clipboard_paste", { id, mode });
}

export async function clipboardStatus() {
  if (isMockMode) return (await mock()).status();
  return invoke<ClipStatus>("clipboard_status");
}

export async function clipboardSettings() {
  if (isMockMode) return (await mock()).settings();
  return invoke<ClipSettings>("clipboard_settings_get");
}

export async function clipboardThumbnail(id: string) {
  if (isMockMode) return (await mock()).thumbnail(id);
  return invoke<string | null>("clipboard_thumbnail", { id });
}

/// 缩略图地址：契约给绝对路径，经 convertFileSrc 转 asset://；data URI 原样返回。
export function thumbnailSrc(path: string | null): string | null {
  if (!path) return null;
  if (path.startsWith("data:") || path.startsWith("blob:")) return path;
  if (isMockMode) return path;
  return convertFileSrc(path);
}

/// Esc 收起面板：Tauri 里隐藏窗口；DEV 浏览器没有窗口壳，退化为失焦。
export async function closePanel(): Promise<void> {
  if (isMockMode) {
    (document.activeElement as HTMLElement | null)?.blur();
    return;
  }
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  await getCurrentWindow().hide();
}
