/// 剪贴板命令契约（docs/08-M3功能规格.md 4.2），字段一律 snake_case。
export type ClipKind = "text" | "image" | "file";
export type ClipTextKind = "url" | "email" | "color" | "json" | "command" | "plain";
export type ClipPasteOutcome = "pasted" | "copied_only" | "failed";
export type CaptureMode = "polling" | "on_demand";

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
}

export interface ClipStack {
  ordered_ids: string[];
  total: number;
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
  list(kind: string, limit: number, offset: number): Promise<ClipItem[]>;
  search(query: string, kind: string, limit: number): Promise<ClipItem[]>;
  remove(id: string): Promise<boolean>;
  setPinned(id: string, pinned: boolean): Promise<ClipItem | null>;
  stackList(): Promise<ClipStack>;
  stackPush(id: string): Promise<ClipStack>;
  stackClear(): Promise<ClipStack>;
  paste(id: string, mode: "paste" | "copy"): Promise<ClipPasteResult>;
  status(): Promise<ClipStatus>;
  settings(): Promise<ClipSettings>;
  thumbnail(id: string): Promise<string | null>;
}