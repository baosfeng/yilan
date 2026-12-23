/// 剪贴板命令边界：页面只调这一层；DEV 下转发给内存 mock，Tauri 里走 invoke。
import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { isMockMode } from "../mock";
import type { PinTarget } from "./pin";
import type {
  ClipCollection,
  ClipEditResult,
  ClipItem,
  ClipExportResult,
  ClipImportPreview,
  ClipImportResult,
  ClipLockResult,
  ClipLockStatus,
  ClipPasteResult,
  ClipQuery,
  ClipSearchResult,
  ClipSettings,
  ClipSnippet,
  ClipSnippetInput,
  ClipSource,
  ClipStack,
  ClipStatus,
  ClipTag,
  ClipboardPort,
  SearchMode,
} from "./types";

async function mock(): Promise<ClipboardPort> {
  return (await import("./mock")).mockClipboard;
}

interface QueryArgs {
  kind: string;
  source: string | null;
  pinned: boolean | null;
  tag: string | null;
  collection: number | null;
  limit: number;
  offset: number;
}

function queryArgs(query: ClipQuery, defaultLimit: number): QueryArgs {
  return {
    kind: query.kind ?? "all",
    source: query.source ?? null,
    pinned: query.pinned ?? null,
    tag: query.tag ?? null,
    collection: query.collection ?? null,
    limit: query.limit ?? defaultLimit,
    offset: query.offset ?? 0,
  };
}

/// 列表：类型 / 来源 / 收藏 / 标签 / 集合全部走后端 SQL（M12.5）；收藏过滤不再由前端做。
export async function clipboardList(query: ClipQuery = {}) {
  const args = queryArgs(query, 200);
  if (isMockMode) return (await mock()).list(args);
  return invoke<ClipItem[]>("clipboard_list", { ...args });
}

/// 单条读取（名称命中合并 / 预览原文用）。
export async function clipboardGet(id: string) {
  if (isMockMode) return (await mock()).get(id);
  return invoke<ClipItem | null>("clipboard_get", { id });
}

/// 搜索：走 M12.2 新命令，带模式、过滤与可恢复错误；`error` 非空时 `items` 为空。
export async function clipboardSearch(
  query: string,
  filter: ClipQuery = {},
  mode: SearchMode = "mixed",
) {
  const args = queryArgs(filter, 100);
  if (isMockMode) return (await mock()).search(query, args, mode);
  return invoke<ClipSearchResult>("clipboard_search_mode", {
    query,
    kind: args.kind,
    source: args.source,
    pinned: args.pinned,
    tag: args.tag,
    collection: args.collection,
    limit: args.limit,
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

/// 粘贴已渲染的任意文本（片段占位符填写结果）。
export async function clipboardPasteText(text: string, mode: "paste" | "copy") {
  if (isMockMode) return (await mock()).pasteText(text, mode);
  return invoke<ClipPasteResult>("clipboard_paste_text", { text, mode });
}

/// 暂停 / 恢复采集（⌘T）：minutes 省略即一直暂停到手动恢复。
export async function clipboardSetPaused(paused: boolean, minutes: number | null = null) {
  if (isMockMode) return (await mock()).setPaused(paused, minutes);
  return invoke<ClipStatus>("clipboard_set_paused", { paused, minutes });
}

/// 自定义显示名（⌘R）：返回更新后的整张名称表。
export async function clipboardNames(): Promise<Record<string, string>> {
  if (isMockMode) return (await mock()).names();
  return invoke<Record<string, string>>("clipboard_names");
}

export async function clipboardSetName(id: string, name: string): Promise<Record<string, string>> {
  if (isMockMode) return (await mock()).setName(id, name);
  return invoke<Record<string, string>>("clipboard_set_name", { id, name });
}

/// 条上方浮层开关时调整弹出条窗口高度（原生窗口；DEV 浏览器无操作）。
export async function clipboardPopupResize(height: number): Promise<void> {
  if (isMockMode) return;
  await invoke("clipboard_popup_resize", { height });
}

/// 收起独立弹出条窗口（DEV 浏览器由页面内 dismissed 态演示）。
export async function clipboardPopupHide(): Promise<void> {
  if (isMockMode) return;
  await invoke("clipboard_popup_hide");
}

/// 打开主面板（空态 / 动作菜单出口）：收起弹出条并唤起主面板窗口。
export async function openMainPanel(): Promise<void> {
  if (isMockMode) return;
  await invoke("clipboard_popup_open_panel");
}

/// 打开系统设置 › 隐私与安全性 › 辅助功能（无权限降级提示的「去开启」）。
export async function openAccessibilitySettings(): Promise<boolean> {
  if (isMockMode) return true;
  return invoke<boolean>("system_permission_open_settings", { kind: "accessibility" });
}

/// M16.2：把剪贴板条目贴到屏幕（文本 / 颜色 → 对应命令；图片 / 文件走 snip_pin_create_file）。
export async function clipboardPin(target: PinTarget): Promise<number> {
  if (isMockMode) return 0;
  switch (target.kind) {
    case "text":
      return invoke<number>("snip_pin_create_text", { text: target.text, x: null, y: null });
    case "color":
      return invoke<number>("snip_pin_create_color", { hex: target.hex, x: null, y: null });
    case "file":
      return invoke<number>("snip_pin_create_file", { path: target.path, x: null, y: null });
  }
}

/// 立即采集一次（面板页头「立即采集」）：按需模式 / 手动触发；空或被忽略返回 null。
/// DEV mock 没有系统剪贴板，固定返回 null（不伪造条目）。
export async function clipboardCaptureNow(): Promise<ClipItem | null> {
  if (isMockMode) return null;
  return invoke<ClipItem | null>("clipboard_capture_now");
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

/// 图片另存（M16.2 · G7）：`dir` 来自 settings_pick_directory；返回目标绝对路径或中文错误。
export async function clipboardImageSave(id: string, dir: string): Promise<string> {
  if (isMockMode) throw new Error("mock 模式不支持图片另存");
  return invoke<string>("clipboard_image_save", { id, dir });
}

/// 最近来源（M12.3）：条数 + 名字，按最后一次出现时间倒序；空来源显示「—」。
export async function clipboardSources(limit = 8) {
  if (isMockMode) return (await mock()).sources(limit);
  return invoke<ClipSource[]>("clipboard_sources", { limit });
}

/// 导出整库：不传目录 → 默认 ~/Downloads/yilan-clipboard/；传 `targetDir`（来自系统目录选择器）则导出到该目录。
/// `includeSecret` 默认 false：敏感条目跳过；显式 true 才包含（M16.4 · G8）。
export async function clipboardExport(targetDir?: string, includeSecret = false) {
  if (isMockMode) return (await mock()).exportBackup(targetDir, includeSecret);
  return invoke<ClipExportResult>("clipboard_export", { targetDir: targetDir ?? null, includeSecret });
}

// ---- M16.4：敏感标记 / 链接预览 / 口令锁 ----
export async function clipboardSetSecret(id: string, secret: boolean) {
  if (isMockMode) return (await mock()).setSecret(id, secret);
  return invoke<ClipItem | null>("clipboard_set_secret", { id, secret });
}

export async function clipboardRevealSecret(id: string) {
  if (isMockMode) return (await mock()).revealSecret(id);
  return invoke<ClipItem | null>("clipboard_reveal_secret", { id });
}

export async function clipboardLockStatus() {
  if (isMockMode) return (await mock()).lockStatus();
  return invoke<ClipLockStatus>("clipboard_lock_status");
}

export async function clipboardLockSetPasscode(current: string, passcode: string) {
  if (isMockMode) return (await mock()).lockSetPasscode(current, passcode);
  return invoke<ClipLockResult>("clipboard_lock_set_passcode", { current, passcode });
}

export async function clipboardLockClearPasscode(current: string) {
  if (isMockMode) return (await mock()).lockClearPasscode(current);
  return invoke<ClipLockResult>("clipboard_lock_clear_passcode", { current });
}

export async function clipboardLock() {
  if (isMockMode) return (await mock()).lock();
  return invoke<ClipLockStatus>("clipboard_lock");
}

export async function clipboardLockUnlock(passcode: string) {
  if (isMockMode) return (await mock()).unlock(passcode);
  return invoke<ClipLockResult>("clipboard_lock_unlock", { passcode });
}

export async function clipboardLockTouch() {
  if (isMockMode) return (await mock()).lockTouch();
  return invoke<ClipLockStatus>("clipboard_lock_touch");
}

/// 导入预检：只读清单，给确认浮层展示「哪个包 / 多少条 / 备份落哪」。
export async function clipboardImportPreview(dir?: string | null) {
  if (isMockMode) return (await mock()).importPreview(dir ?? null);
  return invoke<ClipImportPreview>("clipboard_import_preview", { dir: dir ?? null });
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

// ---- M12.5 标签 / 集合 ----
export async function clipboardTags() {
  if (isMockMode) return (await mock()).tags();
  return invoke<ClipTag[]>("clipboard_tags");
}

export async function clipboardCollections() {
  if (isMockMode) return (await mock()).collections();
  return invoke<ClipCollection[]>("clipboard_collections");
}

/// 新建（id 不传）或改名集合；重名 / 非法名返回 null。
export async function clipboardSaveCollection(name: string, id: number | null = null) {
  if (isMockMode) return (await mock()).saveCollection(name, id);
  return invoke<ClipCollection | null>("clipboard_collection_save", { id, name });
}

export async function clipboardDeleteCollection(id: number) {
  if (isMockMode) return (await mock()).deleteCollection(id);
  return invoke<boolean>("clipboard_collection_delete", { id });
}

export async function clipboardSetTags(id: string, tags: string[]) {
  if (isMockMode) return (await mock()).setTags(id, tags);
  return invoke<ClipItem | null>("clipboard_set_tags", { id, tags });
}

export async function clipboardSetCollections(id: string, collectionIds: number[]) {
  if (isMockMode) return (await mock()).setCollections(id, collectionIds);
  return invoke<ClipItem | null>("clipboard_set_collections", { id, collectionIds });
}

// ---- M12.7 编辑 / 排序 / 批量 / 最近删除 ----
export async function clipboardEditText(id: string, text: string) {
  if (isMockMode) return (await mock()).editText(id, text);
  return invoke<ClipEditResult>("clipboard_edit_text", { id, text });
}

export async function clipboardReorder(ids: string[]) {
  if (isMockMode) return (await mock()).reorder(ids);
  return invoke<boolean>("clipboard_reorder", { ids });
}

export async function clipboardDeleteMany(ids: string[]) {
  if (isMockMode) return (await mock()).deleteMany(ids);
  return invoke<number>("clipboard_delete_many", { ids });
}

export async function clipboardSetPinnedMany(ids: string[], pinned: boolean) {
  if (isMockMode) return (await mock()).setPinnedMany(ids, pinned);
  return invoke<number>("clipboard_set_pinned_many", { ids, pinned });
}

export async function clipboardTrash() {
  if (isMockMode) return (await mock()).trash();
  return invoke<ClipItem[]>("clipboard_trash");
}

export async function clipboardRestore(ids: string[]) {
  if (isMockMode) return (await mock()).restore(ids);
  return invoke<number>("clipboard_restore", { ids });
}

export async function clipboardPurgeTrash() {
  if (isMockMode) return (await mock()).purgeTrash();
  return invoke<number>("clipboard_purge_trash");
}

// ---- M12.6 片段 ----
export async function clipboardSnippets() {
  if (isMockMode) return (await mock()).snippets();
  return invoke<ClipSnippet[]>("clipboard_snippets");
}

export async function clipboardSaveSnippet(input: ClipSnippetInput) {
  if (isMockMode) return (await mock()).saveSnippet(input);
  return invoke<ClipSnippet | null>("clipboard_snippet_save", { input });
}

export async function clipboardDeleteSnippet(id: string) {
  if (isMockMode) return (await mock()).deleteSnippet(id);
  return invoke<boolean>("clipboard_snippet_delete", { id });
}

export async function clipboardRenderTemplate(body: string) {
  if (isMockMode) return (await mock()).renderTemplate(body);
  return invoke<string>("clipboard_template_render", { body });
}

export async function clipboardPasteSnippet(id: string, mode: "paste" | "copy") {
  if (isMockMode) return (await mock()).pasteSnippet(id, mode);
  return invoke<ClipPasteResult>("clipboard_snippet_paste", { id, mode });
}

/// 粘贴已渲染的片段文本并累计使用次数。
export async function clipboardSnippetPasteText(id: string, text: string, mode: "paste" | "copy") {
  if (isMockMode) return (await mock()).snippetPasteText(id, text, mode);
  return invoke<ClipPasteResult>("clipboard_snippet_paste_text", { id, text, mode });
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
