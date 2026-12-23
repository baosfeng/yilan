/// 剪贴板命令契约（docs/08-M3功能规格.md 4.2），字段一律 snake_case。
export type ClipKind = "text" | "image" | "file";
export type ClipTextKind = "url" | "email" | "color" | "json" | "command" | "plain";
export type ClipPasteOutcome = "pasted" | "copied_only" | "failed";
export type CaptureMode = "polling" | "on_demand";
/// 列表排序模式（M16.2 · G3）；搜索有 query 时仍按相关度。
export type ClipSortMode = "lastCopiedAt" | "firstCopiedAt" | "numberOfCopies";
export type ClipPinTo = "top" | "bottom";

/// 导出 / 导入结果条（UI 局部状态，不是后端契约）。
export interface BackupNotice {
  kind: "export" | "import";
  ok: boolean;
  text: string;
  path: string;
}

/// 搜索模式（M12.2）：混合 = 模糊 ∪ 正则，等价 M3 老行为。
export type SearchMode = "mixed" | "exact" | "fuzzy" | "regex";

/// 面板过滤集合：pinned 也走后端 `pinned=true`（M12.5），不再在结果集上过滤。
export type ClipFilter = "all" | ClipKind | "pinned";

/// 列表 / 搜索共用的过滤条件（M12.5）：全部 AND 叠加，null / undefined = 不过滤。
export interface ClipQuery {
  kind?: string;
  source?: string | null;
  pinned?: boolean | null;
  tag?: string | null;
  collection?: number | null;
  limit?: number;
  offset?: number;
}

/// 链接预览缓存（M16.4 · G6）：仅 status=ok 时下发。
export interface ClipLinkMeta {
  content_hash?: string;
  url: string;
  title?: string | null;
  site?: string | null;
  icon?: string | null;
  image?: string | null;
  fetched_at?: number;
  status?: string;
}

export interface ClipItem {
  id: string;
  kind: ClipKind;
  text: string | null;
  preview: string;
  image_path: string | null;
  thumb_path: string | null;
  image_width: number | null;
  image_height: number | null;
  size_bytes?: number | null;
  text_kind: ClipTextKind | null;
  content_hash: string;
  source_bundle_id: string | null;
  source_app_name: string | null;
  copy_count: number;
  is_pinned: boolean;
  created_at: number;
  pinned_at: number | null;
  stack_position: number | null;
  truncated: boolean;
  /// 有 RTF / HTML 原文（M12.4）：粘贴默认保留格式。
  has_rich?: boolean;
  /// 采集时富格式被降级丢弃（超阈值 / 非 UTF-8），只能按纯文本粘贴。
  rtf_dropped?: boolean;
  /// 标签（M12.5），按名字升序。
  tags: string[];
  /// 所属集合 id，升序。
  collection_ids: number[];
  /// 手动排序位（M12.7）；null = 未手动排序，回落 created_at 倒序。
  sort_order: number | null;
  /// 最近一次用户编辑正文的时间。
  edited_at: number | null;
  /// 图片 OCR 文本（M16.1）；未识别 / 无文字 / 非图片为 null。
  ocr_text?: string | null;
  /// 图片 OCR 状态（M16.1）；缺省视为 none。
  ocr_state?: "none" | "pending" | "done" | "failed";
  /// 搜索命中范围（M16.2 · G5）：preview 的 Unicode 标量下标，左闭右开。
  ranges?: [number, number][];
  /// 敏感条目标记（M16.4 · G8）：为 true 时 text / preview / link 已由后端掩码。
  secret?: boolean;
  /// 链接视觉预览（M16.4 · G6）：仅文本 URL 且缓存 status=ok 时有值。
  link?: ClipLinkMeta | null;
  /// 自定义显示名（M21 弹出条 ⌘R）：由前端按 id 合并侧车名称表，后端列表不下发。
  name?: string | null;
}

/// 标签聚合（M12.5）。
export interface ClipTag {
  name: string;
  count: number;
}

/// 集合（M12.5）。
export interface ClipCollection {
  id: number;
  name: string;
  count: number;
  created_at: number;
}

/// 片段（M12.6）。
export interface ClipSnippet {
  id: string;
  name: string;
  body: string;
  created_at: number;
  updated_at: number;
  use_count: number;
}

export interface ClipSnippetInput {
  id: string | null;
  name: string;
  body: string;
}

/// 编辑正文结果（M12.7）。
export interface ClipEditResult {
  ok: boolean;
  item: ClipItem | null;
  message: string;
}

export interface ClipStack {
  ordered_ids: string[];
  total: number;
}

/// 来源 App 聚合项（M12.3）：`bundle_id` 为空表示拿不到来源，UI 显示「—」。
export interface ClipSource {
  bundle_id: string | null;
  app_name: string | null;
  count: number;
}

/// 搜索返回：`error` 非空时 `items` 一定为空（非法正则不返回半截结果）。
export interface ClipSearchResult {
  items: ClipItem[];
  error: string | null;
  mode: SearchMode;
  /// 命中高亮（M16.2 · G5）；旧后端缺省为空数组。
  highlights?: { id: string; ranges: [number, number][] }[];
}

/// 导出结果：`dir` 是包目录绝对路径，用于「在访达中显示」。
export interface ClipExportResult {
  ok: boolean;
  dir: string;
  items: number;
  images: number;
  message: string;
}

/// 导入预检：确认浮层展示「哪个包 / 多少条 / 备份落哪」。
export interface ClipImportPreview {
  ok: boolean;
  dir: string;
  items: number;
  images: number;
  backup_path: string;
  message: string;
}

/// 合并导入结果：导入 / 跳过 / 图片恢复数 + 自动备份路径。
export interface ClipImportResult {
  ok: boolean;
  dir: string;
  imported: number;
  skipped: number;
  images: number;
  backup_path: string | null;
  message: string;
}

export interface ClipStatus {
  running: boolean;
  paused: boolean;
  paused_until: number;
  capture_mode: CaptureMode;
  db_ready: boolean;
  item_count: number;
  capacity_bytes: number;
  image_dir_bytes: number;
  accessibility: boolean;
  clipboard_access: "ok" | "denied" | "unknown";
  /// 全局热键是否注册成功（M12.7）；state = ok / occupied / invalid。
  hotkey_available: boolean;
  hotkey_state: "ok" | "occupied" | "invalid";
  hotkey_reason: string | null;
}

/// 口令锁屏状态（M16.4 · G9 阶段 A）。
export interface ClipLockStatus {
  locked: boolean;
  enabled: boolean;
  has_passcode: boolean;
  timeout_secs: number;
  retry_after_secs: number;
  /// G9-B：口令存在即数据库（SQLCipher）与图片（AES-256-GCM）加密。
  encrypted: boolean;
  /// 最近一次启用加密前的明文库备份路径（没有则 null）。
  backup_path?: string | null;
}

/// 口令操作结果（设置 / 清除 / 解锁共用）。
export interface ClipLockResult {
  ok: boolean;
  message: string;
  retry_after_secs: number;
}

export interface ClipPasteResult {
  outcome: ClipPasteOutcome;
  message: string;
  target_bundle_id: string | null;
}

export interface ClipSettings {
  capture_mode: CaptureMode;
  max_items: number;
  retention_days: number;
  max_bytes: number;
  ignored_bundle_ids: string[];
  hotkey: { modifiers: string[]; key: string };
  sort_mode?: ClipSortMode;
  pin_to?: ClipPinTo;
  ignored_patterns?: string[];
  quick_mode_enabled?: boolean;
  show_special_symbols?: boolean;
  image_ocr_enabled?: boolean;
  link_preview_enabled?: boolean;
  lock_enabled?: boolean;
  lock_timeout_secs?: number;
}

/// 命令入口的统一形状：真实 invoke 与 DEV mock 都实现它，页面只认这一层。
export interface ClipboardPort {
  list(query: ClipQuery): Promise<ClipItem[]>;
  get(id: string): Promise<ClipItem | null>;
  search(query: string, filter: ClipQuery, mode: SearchMode): Promise<ClipSearchResult>;
  sources(limit: number): Promise<ClipSource[]>;
  remove(id: string): Promise<boolean>;
  setPinned(id: string, pinned: boolean): Promise<ClipItem | null>;
  stackList(): Promise<ClipStack>;
  stackPush(id: string): Promise<ClipStack>;
  stackClear(): Promise<ClipStack>;
  paste(id: string, mode: "paste" | "copy", plainText?: boolean): Promise<ClipPasteResult>;
  setPaused(paused: boolean, minutes?: number | null): Promise<ClipStatus>;
  status(): Promise<ClipStatus>;
  settings(): Promise<ClipSettings>;
  thumbnail(id: string): Promise<string | null>;
  // ---- M16.4 链接预览 / 敏感 / 口令锁 ----
  setSecret(id: string, secret: boolean): Promise<ClipItem | null>;
  revealSecret(id: string): Promise<ClipItem | null>;
  lockStatus(): Promise<ClipLockStatus>;
  lockSetPasscode(current: string, passcode: string): Promise<ClipLockResult>;
  lockClearPasscode(current: string): Promise<ClipLockResult>;
  lock(): Promise<ClipLockStatus>;
  unlock(passcode: string): Promise<ClipLockResult>;
  lockTouch(): Promise<ClipLockStatus>;
  /// 不传目录 → 默认 ~/Downloads/yilan-clipboard/；传目录（系统选择器）→ 导出到该目录。
  exportBackup(targetDir?: string, includeSecret?: boolean): Promise<ClipExportResult>;
  importPreview(dir?: string | null): Promise<ClipImportPreview>;
  importBackup(dir: string): Promise<ClipImportResult>;
  reveal(path: string): Promise<boolean>;
  // ---- M12.5 标签 / 集合 ----
  tags(): Promise<ClipTag[]>;
  collections(): Promise<ClipCollection[]>;
  saveCollection(name: string, id?: number | null): Promise<ClipCollection | null>;
  deleteCollection(id: number): Promise<boolean>;
  setTags(id: string, tags: string[]): Promise<ClipItem | null>;
  setCollections(id: string, collectionIds: number[]): Promise<ClipItem | null>;
  // ---- M12.7 编辑 / 排序 / 批量 / 最近删除 ----
  editText(id: string, text: string): Promise<ClipEditResult>;
  reorder(ids: string[]): Promise<boolean>;
  deleteMany(ids: string[]): Promise<number>;
  setPinnedMany(ids: string[], pinned: boolean): Promise<number>;
  trash(): Promise<ClipItem[]>;
  restore(ids: string[]): Promise<number>;
  purgeTrash(): Promise<number>;
  // ---- M12.6 片段 ----
  snippets(): Promise<ClipSnippet[]>;
  saveSnippet(input: ClipSnippetInput): Promise<ClipSnippet | null>;
  deleteSnippet(id: string): Promise<boolean>;
  renderTemplate(body: string): Promise<string>;
  pasteSnippet(id: string, mode: "paste" | "copy"): Promise<ClipPasteResult>;
  pasteText(text: string, mode: "paste" | "copy"): Promise<ClipPasteResult>;
  snippetPasteText(id: string, text: string, mode: "paste" | "copy"): Promise<ClipPasteResult>;
  names(): Promise<Record<string, string>>;
  setName(id: string, name: string): Promise<Record<string, string>>;
}
