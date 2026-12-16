/// 剪贴板命令边界：页面只调这一层；DEV 下转发给内存 mock，Tauri 里走 invoke。
import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { isMockMode } from "../mock";
import type {
  ClipItem,
  ClipExportResult,
  ClipImportPreview,
  ClipImportResult,
  ClipPasteResult,
  ClipSearchResult,
  ClipSettings,
  ClipSource,
  ClipStack,
  ClipStatus,
  ClipboardPort,
  SearchMode,
} from "./types";

async function mock(): Promise<ClipboardPort> {
  return (await import("./mock")).mockClipboard;
}

/// 列表：类型 + 来源双过滤（M12.3）。`source` 为 bundle id，空来源用哨兵 `__none__`。
export async function clipboardList(
  kind = "all",
  source: string | null = null,
  limit = 200,
  offset = 0,
) {
  if (isMockMode) return (await mock()).list(kind, source, limit, offset);
  return invoke<ClipItem[]>("clipboard_list", { kind, source, limit, offset });
}

/// 搜索：走 M12.2 新命令，带模式与可恢复错误；`error` 非空时 `items` 为空。
export async function clipboardSearch(
  query: string,
  kind = "all",
  source: string | null = null,
  limit = 100,
  mode: SearchMode = "mixed",
) {
  if (isMockMode) return (await mock()).search(query, kind, source, limit, mode);
  return invoke<ClipSearchResult>("clipboard_search_mode", {
    query,
    kind,
    source,
    limit,
    mode,
  });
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

/// 粘贴：`plainText` 为 true 时只写纯文本（⇧↵ / 详情区「纯文本」按钮）。
export async function clipboardPaste(
  id: string,
  mode: "paste" | "copy",
  plainText = false,
) {
  if (isMockMode) return (await mock()).paste(id, mode, plainText);
  return invoke<ClipPasteResult>("clipboard_paste", { id, mode, plainText });
}

export async function clipboardStatus() {
  if (isMockMode) return (await mock()).status();
  return invoke<ClipStatus>("clipboard_status");
}

export async function clipboardSettings() {
  if (isMockMode) return (await mock()).settings();
  return invoke<ClipSettings>("clipboard_settings_get");
}

/// ⌘1–9 快速粘贴开关：读设置里的 `clipboard.quickPasteEnabled`。
///
/// 走已有的 `settings_get`（只读，不新增后端命令）；调用方只在按键时读，页面侧带 500ms 缓存，
/// 保证设置里关掉开关后 1s 内生效。取不到设置按「关闭」处理：宁可不贴，也不跟用户的开关对着干。
export async function quickPasteEnabled(): Promise<boolean> {
  if (isMockMode) return true;
  try {
    const settings = await invoke<{ clipboard?: { quickPasteEnabled?: boolean } }>("settings_get");
    return settings.clipboard?.quickPasteEnabled !== false;
  } catch {
    return false;
  }
}

export async function clipboardThumbnail(id: string) {
  if (isMockMode) return (await mock()).thumbnail(id);
  return invoke<string | null>("clipboard_thumbnail", { id });
}

/// 最近来源（M12.3）：条数 + 名字，按最后一次出现时间倒序；空来源显示「—」。
export async function clipboardSources(limit = 8) {
  if (isMockMode) return (await mock()).sources(limit);
  return invoke<ClipSource[]>("clipboard_sources", { limit });
}

/// 导出整库：不传目录 → 默认 ~/Downloads/yilan-clipboard/；返回包目录绝对路径。
export async function clipboardExport() {
  if (isMockMode) return (await mock()).exportBackup();
  return invoke<ClipExportResult>("clipboard_export", {});
}

/// 导入预检：只读清单，给确认浮层展示「哪个包 / 多少条 / 备份落哪」。
export async function clipboardImportPreview() {
  if (isMockMode) return (await mock()).importPreview();
  return invoke<ClipImportPreview>("clipboard_import_preview", {});
}

/// 真正导入：先自动备份现有库，再单事务合并；失败整批回滚。
export async function clipboardImport(dir: string) {
  if (isMockMode) return (await mock()).importBackup(dir);
  return invoke<ClipImportResult>("clipboard_import", { dir });
}

/// 在访达中显示导出的包目录（macOS `open -R`）。
export async function clipboardReveal(path: string) {
  if (isMockMode) return (await mock()).reveal(path);
  return invoke<boolean>("clipboard_reveal", { path });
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
