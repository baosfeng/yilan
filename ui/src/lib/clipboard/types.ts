/// 剪贴板命令契约（docs/08-M3功能规格.md 4.2），字段一律 snake_case。
export type ClipKind = "text" | "image" | "file";
export type ClipTextKind = "url" | "email" | "color" | "json" | "command" | "plain";
export type ClipPasteOutcome = "pasted" | "copied_only" | "failed";
export type CaptureMode = "polling" | "on_demand";

/// 导出 / 导入结果条（UI 局部状态，不是后端契约）。
export interface BackupNotice {
  kind: "export" | "import";
  ok: boolean;
  text: string;
  path: string;
}

/// 搜索模式（M12.2）：混合 = 模糊 ∪ 正则，等价 M3 老行为。
export type SearchMode = "mixed" | "exact" | "fuzzy" | "regex";

/// 面板过滤集合：后端只认 all/text/image/file，pinned 由前端在结果上过滤。
export type ClipFilter = "all" | ClipKind | "pinned";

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
}

/// 命令入口的统一形状：真实 invoke 与 DEV mock 都实现它，页面只认这一层。
export interface ClipboardPort {
  list(kind: string, source: string | null, limit: number, offset: number): Promise<ClipItem[]>;
  search(
    query: string,
    kind: string,
    source: string | null,
    limit: number,
    mode: SearchMode,
  ): Promise<ClipSearchResult>;
  sources(limit: number): Promise<ClipSource[]>;
  remove(id: string): Promise<boolean>;
  setPinned(id: string, pinned: boolean): Promise<ClipItem | null>;
  stackList(): Promise<ClipStack>;
  stackPush(id: string): Promise<ClipStack>;
  stackClear(): Promise<ClipStack>;
  paste(id: string, mode: "paste" | "copy", plainText?: boolean): Promise<ClipPasteResult>;
  status(): Promise<ClipStatus>;
  settings(): Promise<ClipSettings>;
  thumbnail(id: string): Promise<string | null>;
  exportBackup(): Promise<ClipExportResult>;
  importPreview(): Promise<ClipImportPreview>;
  importBackup(dir: string): Promise<ClipImportResult>;
  reveal(path: string): Promise<boolean>;
}
