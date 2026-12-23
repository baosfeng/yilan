/// DEV 模式内存 mock：只在 Vite dev 且非 Tauri 宿主时启用（见 ../mock.ts 的 isMockMode）。
/// 种子覆盖 8 条历史（含收藏 / 富文本 / 标签 / 集合）、2 个集合、3 个片段、栈 3 条。
/// URL 开关：?clip=empty 空态；?clip=noax 无辅助功能权限；?clip=hotkey 热键被占用；?clip=hotkeyinvalid 热键配置非法。
import { matchesSource } from "./source";
import { normalizeTag } from "./organize";
import { renderTemplate } from "./template";
import { SECRET_MASK } from "./secret";
import { sorted } from "./sort";
import type {
  ClipItem,
  ClipExportResult,
  ClipCollection,
  ClipEditResult,
  ClipImportPreview,
  ClipImportResult,
  ClipPasteResult,
  ClipQuery,
  ClipSearchResult,
  ClipSettings,
  ClipPinTo,
  ClipSortMode,
  ClipSnippet,
  ClipSnippetInput,
  ClipSource,
  ClipStack,
  ClipStatus,
  ClipTag,
  ClipboardPort,
  SearchMode,
} from "./types";

const params = new URLSearchParams(typeof location === "undefined" ? "" : location.search);
const MODE = params.get("clip");
const EMPTY = MODE === "empty";
const NO_AX = MODE === "noax";
const LIST_FAILS = MODE === "failed";
const LOCKED_VIEW = MODE === "locked";
const HOTKEY_STATE = MODE === "hotkey" ? "occupied" : MODE === "hotkeyinvalid" ? "invalid" : "ok";
const HOTKEY_REASON =
  HOTKEY_STATE === "occupied"
    ? "快捷键 ⌥⌘V 注册失败，可能被其他应用占用：already registered"
    : HOTKEY_STATE === "invalid"
      ? "不支持的按键：⌥⌘X"
      : null;

/// 本地 SVG 缩略图：不引外部图片，data URI 在浏览器与 Tauri 都能直接渲染。
function svgThumb(from: string, to: string, label: string): string {
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="320" height="208" viewBox="0 0 320 208">` +
    `<defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1">` +
    `<stop offset="0" stop-color="${from}"/><stop offset="1" stop-color="${to}"/>` +
    `</linearGradient></defs>` +
    `<rect width="320" height="208" fill="url(#g)"/>` +
    `<circle cx="252" cy="56" r="30" fill="rgba(255,255,255,.18)"/>` +
    `<path d="M20 178 L108 94 L168 150 L214 112 L300 182 L20 182 Z" fill="rgba(15,23,42,.18)"/>` +
    `<text x="20" y="38" fill="rgba(255,255,255,.92)" font-family="-apple-system, sans-serif" font-size="17" font-weight="600">${label}</text>` +
    `</svg>`;
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}

const NOW = Date.now() / 1000;
const IMAGE_DIR = "/Users/bsfeng/Library/Application Support/yilan/clipboard/images";

type SeedItem = Omit<ClipItem, "tags" | "collection_ids" | "sort_order" | "edited_at"> &
  Partial<Pick<ClipItem, "tags" | "collection_ids" | "sort_order" | "edited_at">>;

const seedBase: SeedItem[] = [
  {
    id: "clip-01", kind: "text", text_kind: "url",
    text: "https://github.com/yilan/app/releases/tag/v0.2.0",
    preview: "https://github.com/yilan/app/releases/tag/v0.2.0",
    image_path: null, thumb_path: null, image_width: null, image_height: null,
    content_hash: "9f1c0a", source_bundle_id: "com.apple.Safari", source_app_name: "Safari",
    copy_count: 2, is_pinned: true, created_at: NOW - 150, pinned_at: NOW - 90,
    stack_position: null, truncated: false,
    link: {
      content_hash: "9f1c0a",
      url: "https://github.com/yilan/app/releases/tag/v0.2.0",
      title: "Release v0.2.0 · yilan/app",
      site: "github.com",
      icon: null,
      image: null,
      fetched_at: NOW,
      status: "ok",
    },
    tags: ["链接", "收藏"], collection_ids: [1],
  },
  {
    id: "clip-02", kind: "text", text_kind: "command",
    text: "pnpm --dir ui check && pnpm --dir ui build",
    preview: "pnpm --dir ui check && pnpm --dir ui build",
    image_path: null, thumb_path: null, image_width: null, image_height: null,
    content_hash: "4b7e21", source_bundle_id: "com.apple.Terminal", source_app_name: "Terminal",
    copy_count: 5, is_pinned: false, created_at: NOW - 45, pinned_at: null,
    stack_position: null, truncated: false,
    tags: ["命令", "开发"], collection_ids: [1, 2],
  },
  {
    id: "clip-03", kind: "text", text_kind: "json",
    text: `{\n  "capture_mode": "polling",\n  "paused": false,\n  "max_items": 500,\n  "retention_days": 30\n}`,
    preview: `{"capture_mode":"polling","paused":false,"max_items":500}`,
    image_path: null, thumb_path: null, image_width: null, image_height: null,
    content_hash: "c3a809", source_bundle_id: "com.apple.Terminal", source_app_name: "Terminal",
    copy_count: 1, is_pinned: false, created_at: NOW - 300, pinned_at: null,
    stack_position: null, truncated: false, tags: ["开发"],
  },
  {
    id: "clip-04", kind: "image", text_kind: null, text: null,
    preview: "截图 3024 × 1964",
    image_path: `${IMAGE_DIR}/5d1f8c24b0.png`,
    thumb_path: svgThumb("#2f6bff", "#8b5cf6", "Screenshot 3024 × 1964"),
    image_width: 3024, image_height: 1964,
    content_hash: "5d1f8c24b0", source_bundle_id: "com.apple.screencaptureui", source_app_name: "截图",
    copy_count: 1, is_pinned: false, created_at: NOW - 900, pinned_at: null,
    stack_position: null, truncated: false,
    ocr_text: "发票 INV-2026\n金额 ¥128.00\n购买方：一览科技", ocr_state: "done",
  },
  {
    id: "clip-05", kind: "text", text_kind: "plain",
    text: "M3 剪贴板前端验收清单：页头条数/上限、类型过滤、卡片流、底部常驻详情区（102pt）、Paste Stack、键盘导航、空态与降级。面板外框固定 520×620，内容区滚动不为详情区让位。",
    preview: "M3 剪贴板前端验收清单：页头条数/上限、类型过滤、卡片流、底部常驻详情区…",
    image_path: null, thumb_path: null, image_width: null, image_height: null,
    content_hash: "e7b402", source_bundle_id: "com.apple.Notes", source_app_name: "备忘录",
    copy_count: 3, is_pinned: false, created_at: NOW - 1800, pinned_at: null,
    stack_position: null, truncated: false,
    has_rich: true, rtf_dropped: false, tags: ["写作"], collection_ids: [2],
  },
  {
    id: "clip-06", kind: "file", text_kind: null,
    text: "/Users/bsfeng/Desktop/design/shot-01.png\n/Users/bsfeng/Desktop/design/shot-02.png\n/Users/bsfeng/Desktop/design/shot-03.png",
    preview: "3 个文件 · PNG",
    image_path: null, thumb_path: null, image_width: null, image_height: null,
    content_hash: "2ad91f", source_bundle_id: "com.apple.finder", source_app_name: "Finder",
    copy_count: 1, is_pinned: false, created_at: NOW - 3600, pinned_at: null,
    stack_position: null, truncated: false,
  },
  {
    id: "clip-07", kind: "image", text_kind: null, text: null,
    preview: "设计稿 1440 × 900",
    image_path: `${IMAGE_DIR}/b81e44d0aa.webp`,
    thumb_path: svgThumb("#10b981", "#06b6d4", "Design 1440 × 900"),
    image_width: 1440, image_height: 900,
    content_hash: "b81e44d0aa", source_bundle_id: "com.apple.Preview", source_app_name: "预览",
    copy_count: 2, is_pinned: false, created_at: NOW - 7200, pinned_at: null,
    stack_position: null, truncated: false,
  },
  {
    id: "clip-08", kind: "text", text_kind: "plain",
    text: `const items = await invoke<ClipItem[]>("clipboard_list", { kind: "text", limit: 200 });` +
      `\nconst next = items.find((item) => item.id === selectedId);` +
      `\nif (next) detail = next;` +
      `\n// 选择变化后详情区滚回顶部`,
    preview: `const items = await invoke<ClipItem[]>("clipboard_list", { kind: "text"…`,
    image_path: null, thumb_path: null, image_width: null, image_height: null,
    content_hash: "77a1de", source_bundle_id: "com.microsoft.VSCode", source_app_name: "Visual Studio Code",
    copy_count: 7, is_pinned: false, created_at: NOW - 86400, pinned_at: null,
    stack_position: null, truncated: false, tags: ["开发"],
  },
  {
    id: "clip-09", kind: "text", text_kind: "plain",
    text: "示例敏感文本：一次性验证码 482913（mock）",
    preview: "示例敏感文本：一次性验证码 482913（mock）",
    image_path: null, thumb_path: null, image_width: null, image_height: null,
    content_hash: "5e0c7e7", source_bundle_id: "com.apple.Safari", source_app_name: "Safari",
    copy_count: 1, is_pinned: false, created_at: NOW - 30, pinned_at: null,
    stack_position: null, truncated: false, secret: true,
  },
];

const seed: ClipItem[] = seedBase.map((item) => ({
  tags: [],
  collection_ids: [],
  sort_order: null,
  edited_at: null,
  ...item,
}));

let rows: ClipItem[] = EMPTY
  ? []
  : seed.map((item) => ({ ...item, tags: [...item.tags], collection_ids: [...item.collection_ids] }));
/// 栈顺序：队首为 1，与 stack_position 一一对应。
let stackIds: string[] = EMPTY ? [] : ["clip-01", "clip-02", "clip-03"];

/// 集合是管理实体，空历史场景下仍可存在（计数按 0 计算），条内集合 chips 与真实产品一致。
let collections: ClipCollection[] = [
  { id: 1, name: "工作", count: 0, created_at: NOW - 1000 },
  { id: 2, name: "常用模板", count: 0, created_at: NOW - 900 },
];
let nextCollectionId = 3;

interface TrashEntry {
  item: ClipItem;
  deletedAt: number;
}
let trashRows: TrashEntry[] = [];

let snippets: ClipSnippet[] = EMPTY
  ? []
  : [
      {
        id: "snip-01", name: "邮件签名", body: "——\n{{date}} {{weekday}}\n一览",
        created_at: NOW - 2000, updated_at: NOW - 2000, use_count: 4,
      },
      {
        id: "snip-02", name: "发布记录", body: "## {{datetime}}\n- ",
        created_at: NOW - 1500, updated_at: NOW - 1500, use_count: 1,
      },
      {
        id: "snip-03", name: "站会模板", body: "**日期**：{{date}}\n**今日**：\n**阻塞**：",
        created_at: NOW - 1000, updated_at: NOW - 1000, use_count: 0,
      },
    ];

/// DEV 导出/导入的假根目录（真机走 ~/Downloads/yilan-clipboard/）。
const EXPORT_ROOT = "/Users/bsfeng/Downloads/yilan-clipboard";
/// 最近一次「导出」的快照：导入预检与导入都基于它，模拟真实备份包。
let lastExport: { dir: string; items: ClipItem[] } | null = null;

function mockStamp(date: Date): string {
  const pad = (value: number) => String(value).padStart(2, "0");
  return (
    `${date.getFullYear()}${pad(date.getMonth() + 1)}${pad(date.getDate())}` +
    `-${pad(date.getHours())}${pad(date.getMinutes())}${pad(date.getSeconds())}`
  );
}

const SETTINGS: ClipSettings = {
  capture_mode: "polling",
  max_items: 500,
  retention_days: 30,
  max_bytes: 104857600,
  ignored_bundle_ids: [],
  hotkey: { modifiers: ["alt", "meta"], key: "v" },
  link_preview_enabled: true,
  lock_enabled: false,
  lock_timeout_secs: 300,
};

/// DEV mock 的口令锁状态（只活在本页内存；真实后端是 PBKDF2 文件 + 原子锁）。
let mockPasscode: string | null = LOCKED_VIEW ? "yilan" : null;
let mockLocked = LOCKED_VIEW;
let mockFailures = 0;
/// M21 弹出条：暂停状态 + 自定义显示名（与生产侧车名称表同形）。
let mockPaused = false;
let mockPausedUntil = 0;
let mockNames: Record<string, string> = {};

/// 敏感条目对外只给掩码字段（与后端 state.item 同口径）；原文留在 rows 里供 reveal / 复制。
function maskedItem(item: ClipItem): ClipItem {
  if (!item.secret) return item;
  return { ...item, text: null, preview: SECRET_MASK, ocr_text: null, link: null, ranges: [] };
}

function mockLockStatus() {
  let enabled = false;
  try {
    enabled =
      typeof localStorage !== "undefined" &&
      JSON.parse(localStorage.getItem(MOCK_SETTINGS_KEY) ?? "{}").clipboard?.lockEnabled === true;
  } catch {
    enabled = false;
  }
  const encrypted = mockPasscode !== null;
  return {
    locked: mockLocked && mockPasscode !== null,
    enabled: enabled || encrypted,
    has_passcode: mockPasscode !== null,
    timeout_secs: 300,
    retry_after_secs: mockFailures >= 4 ? 1 : 0,
    encrypted,
    backup_path: null,
  };
}

/// mock 设置与 settings/mock.ts 共用 localStorage 键；排序读当前设置，等价真实后端读 settings2。
const MOCK_SETTINGS_KEY = "yilan.settings.mock";

function mockSortMode(): ClipSortMode {
  try {
    if (typeof localStorage === "undefined") return "lastCopiedAt";
    const raw = localStorage.getItem(MOCK_SETTINGS_KEY);
    if (raw) {
      const sort = (JSON.parse(raw) as { clipboard?: { sortMode?: unknown } }).clipboard?.sortMode;
      if (sort === "lastCopiedAt" || sort === "firstCopiedAt" || sort === "numberOfCopies") return sort;
    }
  } catch {
    /* 坏 JSON / 无 localStorage 退回默认排序 */
  }
  return "lastCopiedAt";
}

/// 置顶项位置（M16.4 · G13）：与 mockSortMode 同源读 localStorage，默认 top。
function mockPinTo(): ClipPinTo {
  try {
    if (typeof localStorage === "undefined") return "top";
    const raw = localStorage.getItem(MOCK_SETTINGS_KEY);
    if (raw) {
      const pin = (JSON.parse(raw) as { clipboard?: { pinTo?: unknown } }).clipboard?.pinTo;
      if (pin === "top" || pin === "bottom") return pin;
    }
  } catch {
    /* 坏 JSON / 无 localStorage 退回默认 top */
  }
  return "top";
}

function delay(ms = 50): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

/// stack_position 只由栈顺序派生，避免两处状态各写一份。
function decorate(item: ClipItem): ClipItem {
  const index = stackIds.indexOf(item.id);
  return { ...item, stack_position: index >= 0 ? index + 1 : null };
}

/// 列表 / 搜索共享过滤：kind × source × pinned × tag × collection，全部 AND 叠加。
function matchesQuery(item: ClipItem, query: ClipQuery): boolean {
  if (query.kind && query.kind !== "all" && item.kind !== query.kind) return false;
  if (!matchesSource(item, query.source ?? null)) return false;
  if (query.pinned === true && !item.is_pinned) return false;
  if (query.pinned === false && item.is_pinned) return false;
  const tag = query.tag?.trim().toLowerCase();
  if (tag && !item.tags.some((value) => value.toLowerCase() === tag)) return false;
  if (typeof query.collection === "number" && !item.collection_ids.includes(query.collection)) return false;
  return true;
}

/// 模糊命中（mock 简化版）：子串优先，其次顺序子序列；与后端分档口径一致到「命中/不命中」。
function fuzzyHit(haystack: string, needle: string): boolean {
  const value = haystack.toLowerCase();
  const want = needle.toLowerCase();
  if (value.includes(want)) return true;
  let index = 0;
  for (const ch of want) {
    index = value.indexOf(ch, index);
    if (index < 0) return false;
    index += 1;
  }
  return true;
}

function targets(item: ClipItem): string[] {
  return [item.preview, item.text ?? "", item.source_app_name ?? ""];
}

function compileRegex(needle: string): { regex: RegExp | null; error: string | null } {
  try {
    return { regex: new RegExp(needle, "iu"), error: null };
  } catch (err) {
    return { regex: null, error: `正则表达式无效：${(err as Error).message}` };
  }
}

/// 与后端同口径的四种模式（mock 只保证命中集合一致，排序简化）。
function searchRows(query: string, list: ClipItem[], mode: SearchMode): ClipSearchResult {
  const needle = query.trim();
  if (!needle) return { items: list, error: null, mode };
  const { regex, error } = mode === "regex" || mode === "mixed"
    ? compileRegex(needle)
    : { regex: null, error: null };
  // 正则模式：非法就报错、不返回半截结果；混合模式退化为纯模糊。
  if (mode === "regex" && error) return { items: [], error, mode };
  const hits = list.filter((item) => {
    const hay = targets(item);
    switch (mode) {
      case "exact":
        return hay.some((part) => part.trim().toLowerCase() === needle.toLowerCase());
      case "fuzzy":
        return hay.some((part) => fuzzyHit(part, needle));
      case "regex":
        return hay.some((part) => !!regex && regex.test(part));
      default:
        return hay.some((part) => fuzzyHit(part, needle)) || hay.some((part) => !!regex && regex.test(part));
    }
  });
  return { items: hits, error: null, mode };
}

/// 与 core::clipboard::highlight_ranges 同口径（M16.2 · G5）：
/// exact 整串（trim 后全等）、regex/mixed 的正则命中；fuzzy 不伪造位置。下标按 Unicode 标量。
function highlightRanges(query: string, mode: SearchMode, preview: string): [number, number][] {
  const needle = query.trim();
  const chars = Array.from(preview);
  if (!needle || chars.length === 0) return [];
  if (mode === "exact") {
    return preview.trim().toLowerCase() === needle.toLowerCase() ? [[0, chars.length]] : [];
  }
  if (mode === "regex" || mode === "mixed") {
    const { regex } = compileRegex(needle);
    if (!regex) return [];
    const global = new RegExp(regex.source, regex.flags.includes("g") ? regex.flags : `${regex.flags}g`);
    const ranges: [number, number][] = [];
    for (const hit of preview.matchAll(global)) {
      if (!hit[0]) continue;
      const start = Array.from(preview.slice(0, hit.index ?? 0)).length;
      ranges.push([start, start + Array.from(hit[0]).length]);
    }
    return ranges;
  }
  return [];
}

function stackSnapshot(): ClipStack {
  return { ordered_ids: [...stackIds], total: stackIds.length };
}

/// 最近来源：按最后一次出现时间倒序，空来源排在它该在的位置（名字显示「—」）。
function sourceFacets(limit: number): ClipSource[] {
  const grouped = new Map<string, ClipSource & { at: number }>();
  for (const item of rows) {
    const key = item.source_bundle_id ?? "";
    const current = grouped.get(key);
    if (current) {
      current.count += 1;
      current.at = Math.max(current.at, item.created_at);
    } else {
      grouped.set(key, {
        bundle_id: item.source_bundle_id,
        app_name: item.source_app_name,
        count: 1,
        at: item.created_at,
      });
    }
  }
  return [...grouped.values()]
    .sort((a, b) => b.at - a.at)
    .slice(0, Math.max(0, limit))
    .map(({ at: _at, ...rest }) => rest);
}

function collectionsView(): ClipCollection[] {
  return collections.map((collection) => ({
    ...collection,
    count: rows.filter((item) => item.collection_ids.includes(collection.id)).length,
  }));
}

/// 软删进「最近删除」：清收藏与栈位，保留标签 / 集合 / 图片路径。
function softDelete(ids: string[], at: number): number {
  const moving: ClipItem[] = [];
  rows = rows.filter((item) => {
    if (!ids.includes(item.id)) return true;
    moving.push({ ...item, is_pinned: false, pinned_at: null, stack_position: null });
    return false;
  });
  if (moving.length > 0) {
    stackIds = stackIds.filter((id) => !ids.includes(id));
    for (const item of moving) trashRows.unshift({ item, deletedAt: at });
  }
  return moving.length;
}

function mockHash(text: string): string {
  let hash = 2166136261;
  for (let index = 0; index < text.length; index += 1) {
    hash ^= text.charCodeAt(index);
    hash = Math.imul(hash, 16777619);
  }
  return (hash >>> 0).toString(16).padStart(8, "0");
}

export const mockClipboard: ClipboardPort = {
  async get(id) {
    await delay(10);
    if (LIST_FAILS) throw new Error("mock read failure");
    const item = rows.find((row) => row.id === id);
    return item ? maskedItem(decorate(item)) : null;
  },

  async list(query) {
    await delay();
    if (LIST_FAILS) throw new Error("mock read failure");
    const limit = Math.max(0, query.limit ?? 200);
    const offset = Math.max(0, query.offset ?? 0);
    const hits = sorted(rows.filter((item) => matchesQuery(item, query)), mockSortMode(), mockPinTo());
    return hits.slice(offset, offset + limit).map(decorate).map(maskedItem);
  },

  async search(query, filter, mode) {
    await delay(80);
    if (LIST_FAILS) throw new Error("mock read failure");
    const base = sorted(rows.filter((item) => matchesQuery(item, filter)), mockSortMode(), mockPinTo());
    const result = searchRows(query, base, mode);
    const items = result.items.slice(0, Math.max(0, filter.limit ?? 100)).map((item) => {
      if (item.secret) return maskedItem(decorate(item));
      const ranges = highlightRanges(query, mode, item.preview);
      return { ...decorate(item), ranges };
    });
    return {
      ...result,
      items,
      highlights: items
        .filter((item) => (item.ranges?.length ?? 0) > 0)
        .map((item) => ({ id: item.id, ranges: item.ranges ?? [] })),
    };
  },

  async sources(limit) {
    await delay(20);
    return sourceFacets(limit);
  },

  async remove(id) {
    await delay();
    return softDelete([id], Date.now() / 1000) > 0;
  },

  async setPinned(id, pinned) {
    await delay();
    const index = rows.findIndex((item) => item.id === id);
    if (index < 0) return null;
    rows[index] = { ...rows[index], is_pinned: pinned, pinned_at: pinned ? Date.now() / 1000 : null };
    return decorate(rows[index]);
  },

  async stackList() {
    await delay(20);
    return stackSnapshot();
  },

  async stackPush(id) {
    await delay();
    if (rows.some((item) => item.id === id) && !stackIds.includes(id)) stackIds = [...stackIds, id];
    return stackSnapshot();
  },

  async stackClear() {
    await delay();
    stackIds = [];
    return stackSnapshot();
  },

  async pasteText(text, mode): Promise<ClipPasteResult> {
    await delay(40);
    if (!text.trim()) return { outcome: "failed", message: "内容为空", target_bundle_id: null };
    if (mode === "copy") return { outcome: "copied_only", message: "已复制到剪贴板", target_bundle_id: null };
    if (NO_AX) return { outcome: "copied_only", message: "内容已复制，请手动粘贴", target_bundle_id: null };
    return { outcome: "pasted", message: "已粘贴", target_bundle_id: null };
  },

  async snippetPasteText(id, text, mode): Promise<ClipPasteResult> {
    const snippet = snippets.find((item) => item.id === id);
    if (!snippet) return { outcome: "failed", message: "片段不存在", target_bundle_id: null };
    snippet.use_count += 1;
    return this.pasteText(text, mode);
  },

  async names() {
    await delay(10);
    return { ...mockNames };
  },

  async setName(id, name) {
    await delay(20);
    const trimmed = name.trim().slice(0, 40);
    if (trimmed) mockNames[id] = trimmed;
    else delete mockNames[id];
    return { ...mockNames };
  },

  async paste(id, mode, plainText = false): Promise<ClipPasteResult> {
    await delay(80);
    const item = rows.find((row) => row.id === id);
    if (!item) return { outcome: "failed", message: "条目已不存在", target_bundle_id: null };
    if (mode === "copy") return { outcome: "copied_only", message: "已复制到剪贴板", target_bundle_id: null };
    if (NO_AX) {
      return { outcome: "copied_only", message: "内容已复制，请手动粘贴", target_bundle_id: null };
    }
    const suffix = plainText ? "（纯文本）" : item.has_rich ? "（保留格式）" : "";
    return {
      outcome: "pasted",
      message: `已粘贴到 TextEdit${suffix}`,
      target_bundle_id: "com.apple.TextEdit",
    };
  },

  async status(): Promise<ClipStatus> {
    await delay(20);
    return {
      running: true,
      paused: mockPaused,
      paused_until: mockPausedUntil,
      capture_mode: "polling",
      db_ready: true,
      item_count: rows.length,
      capacity_bytes: 104857600,
      image_dir_bytes: rows.some((item) => item.kind === "image") ? 8388608 : 0,
      accessibility: !NO_AX,
      clipboard_access: "ok",
      hotkey_available: HOTKEY_STATE === "ok",
      hotkey_state: HOTKEY_STATE,
      hotkey_reason: HOTKEY_REASON,
    };
  },

  async setPaused(paused, minutes = null) {
    await delay(20);
    mockPaused = paused;
    mockPausedUntil = paused && minutes && minutes > 0 ? Date.now() / 1000 + minutes * 60 : 0;
    return this.status();
  },

  async settings() {
    await delay(20);
    return { ...SETTINGS, hotkey: { ...SETTINGS.hotkey }, sort_mode: mockSortMode(), pin_to: mockPinTo() };
  },

  async thumbnail(id) {
    await delay(10);
    return rows.find((item) => item.id === id)?.thumb_path ?? null;
  },

  async exportBackup(targetDir?: string, includeSecret = false): Promise<ClipExportResult> {
    await delay(120);
    const stamp = mockStamp(new Date());
    const dir = `${targetDir || EXPORT_ROOT}/yilan-clipboard-${stamp}`;
    const exported = includeSecret ? rows : rows.filter((item) => !item.secret);
    const skipped = rows.length - exported.length;
    lastExport = { dir, items: exported.map((item) => ({ ...item })) };
    const images = exported.filter((item) => item.kind === "image").length;
    return {
      ok: true,
      dir,
      items: exported.length,
      images,
      message: skipped > 0
        ? `已导出 ${exported.length} 条（跳过敏感 ${skipped} 条，图片 ${images} 张）`
        : `已导出 ${exported.length} 条（图片 ${images} 张）`,
    };
  },

  async setSecret(id, secret) {
    await delay();
    const index = rows.findIndex((item) => item.id === id);
    if (index < 0) return null;
    rows[index] = { ...rows[index], secret };
    return maskedItem(rows[index]);
  },

  async revealSecret(id) {
    await delay(30);
    const item = rows.find((row) => row.id === id);
    return item ? { ...decorate(item), ranges: [] } : null;
  },

  async lockStatus() {
    await delay(10);
    return mockLockStatus();
  },

  async lockSetPasscode(current, passcode) {
    await delay(30);
    if (passcode.length < 4) return { ok: false, message: "口令至少 4 个字符", retry_after_secs: 0 };
    if (mockPasscode !== null && current !== mockPasscode) return { ok: false, message: "口令错误", retry_after_secs: 0 };
    mockPasscode = passcode;
    mockFailures = 0;
    return { ok: true, message: "口令已设置", retry_after_secs: 0 };
  },

  async lockClearPasscode(current) {
    await delay(30);
    if (mockPasscode === null) return { ok: true, message: "未设置口令", retry_after_secs: 0 };
    if (current !== mockPasscode) return { ok: false, message: "口令错误", retry_after_secs: 0 };
    mockPasscode = null;
    mockLocked = false;
    mockFailures = 0;
    return { ok: true, message: "口令已清除", retry_after_secs: 0 };
  },

  async lock() {
    await delay(10);
    if (mockPasscode !== null) mockLocked = true;
    return mockLockStatus();
  },

  async unlock(passcode) {
    await delay(30);
    if (mockLockStatus().retry_after_secs > 0) {
      return { ok: false, message: "请 1 秒后再试", retry_after_secs: 1 };
    }
    if (mockPasscode === null || passcode !== mockPasscode) {
      mockFailures += 1;
      return { ok: false, message: "口令错误", retry_after_secs: mockFailures >= 4 ? 1 : 0 };
    }
    mockLocked = false;
    mockFailures = 0;
    return { ok: true, message: "已解锁", retry_after_secs: 0 };
  },

  async lockTouch() {
    return mockLockStatus();
  },

  async importPreview(_dir?: string | null): Promise<ClipImportPreview> {
    await delay(60);
    if (!lastExport) {
      return {
        ok: false,
        dir: "",
        items: 0,
        images: 0,
        backup_path: "",
        message: `${EXPORT_ROOT} 下没有可导入的 yilan-clipboard-* 备份包`,
      };
    }
    const images = lastExport.items.filter((item) => item.kind === "image").length;
    return {
      ok: true,
      dir: lastExport.dir,
      items: lastExport.items.length,
      images,
      backup_path: `/Users/bsfeng/Library/Application Support/yilan/backup-${mockStamp(new Date())}.db`,
      message: `将导入 ${lastExport.items.length} 条（图片 ${images} 张）`,
    };
  },

  async importBackup(dir): Promise<ClipImportResult> {
    await delay(140);
    if (!lastExport || lastExport.dir !== dir) {
      return {
        ok: false,
        dir,
        imported: 0,
        skipped: 0,
        images: 0,
        backup_path: null,
        message: "找不到该备份包，已取消导入",
      };
    }
    const known = new Set(rows.map((item) => item.id));
    const restored = lastExport.items.filter((item) => !known.has(item.id));
    rows = [...rows, ...restored.map((item) => ({ ...item }))];
    return {
      ok: true,
      dir,
      imported: restored.length,
      skipped: lastExport.items.length - restored.length,
      images: restored.filter((item) => item.kind === "image").length,
      backup_path: `/Users/bsfeng/Library/Application Support/yilan/backup-${mockStamp(new Date())}.db`,
      message: `已导入 ${restored.length} 条（跳过 ${lastExport.items.length - restored.length} 条重复）`,
    };
  },

  async reveal(path) {
    await delay(20);
    return path.length > 0;
  },

  // ---- M12.5 标签 / 集合 ----
  async tags(): Promise<ClipTag[]> {
    await delay(20);
    const grouped = new Map<string, ClipTag>();
    for (const item of rows) {
      for (const tag of item.tags) {
        const key = tag.toLowerCase();
        const current = grouped.get(key);
        if (current) current.count += 1;
        else grouped.set(key, { name: tag, count: 1 });
      }
    }
    return [...grouped.values()].sort(
      (a, b) => b.count - a.count || a.name.localeCompare(b.name),
    );
  },

  async collections() {
    await delay(20);
    return collectionsView();
  },

  async saveCollection(name, id = null) {
    await delay();
    const trimmed = name.trim().replace(/\s+/g, " ");
    if (!trimmed) return null;
    if (id !== null && id !== undefined) {
      const found = collections.find((collection) => collection.id === id);
      if (!found) return null;
      if (collections.some((collection) => collection.id !== id && collection.name.toLowerCase() === trimmed.toLowerCase())) return null;
      found.name = trimmed;
      return collectionsView().find((collection) => collection.id === id) ?? null;
    }
    if (collections.some((collection) => collection.name.toLowerCase() === trimmed.toLowerCase())) return null;
    const created: ClipCollection = {
      id: nextCollectionId++,
      name: trimmed,
      count: 0,
      created_at: Date.now() / 1000,
    };
    collections.push(created);
    return { ...created };
  },

  async deleteCollection(id) {
    await delay();
    const before = collections.length;
    collections = collections.filter((collection) => collection.id !== id);
    for (const item of rows) item.collection_ids = item.collection_ids.filter((value) => value !== id);
    return collections.length !== before;
  },

  async setTags(id, tags) {
    await delay();
    const item = rows.find((row) => row.id === id);
    if (!item) return null;
    const seen = new Set<string>();
    const next: string[] = [];
    for (const raw of tags) {
      const tag = normalizeTag(raw);
      if (!tag) continue;
      const key = tag.toLowerCase();
      if (seen.has(key)) continue;
      seen.add(key);
      next.push(tag);
    }
    next.sort((a, b) => a.localeCompare(b));
    item.tags = next;
    return decorate({ ...item });
  },

  async setCollections(id, collectionIds) {
    await delay();
    const item = rows.find((row) => row.id === id);
    if (!item) return null;
    const valid = new Set(collections.map((collection) => collection.id));
    item.collection_ids = [...new Set(collectionIds.filter((value) => valid.has(value)))].sort((a, b) => a - b);
    return decorate({ ...item });
  },

  // ---- M12.7 编辑 / 排序 / 批量 / 最近删除 ----
  async editText(id, text): Promise<ClipEditResult> {
    await delay();
    const item = rows.find((row) => row.id === id);
    if (!item) return { ok: false, item: null, message: "条目已不存在" };
    if (item.kind !== "text") return { ok: false, item: null, message: "仅文本条目可编辑" };
    const normalized = text.replace(/\r\n?/g, "\n");
    if (!normalized.trim()) return { ok: false, item: null, message: "正文不能为空" };
    if (rows.some((row) => row.id !== id && row.text === normalized)) {
      return { ok: false, item: null, message: "已存在相同内容的条目" };
    }
    if (normalized !== item.text) {
      const flat = normalized.replace(/\s+/g, " ");
      item.text = normalized;
      item.preview = flat.length > 48 ? `${flat.slice(0, 48)}…` : flat;
      item.content_hash = mockHash(normalized);
      item.has_rich = false;
      item.rtf_dropped = false;
      item.truncated = false;
    }
    item.edited_at = Date.now() / 1000;
    return { ok: true, item: decorate({ ...item }), message: "已保存" };
  },

  async reorder(ids) {
    await delay();
    ids.forEach((id, index) => {
      const item = rows.find((row) => row.id === id);
      if (item) item.sort_order = index;
    });
    return true;
  },

  async deleteMany(ids) {
    await delay();
    return softDelete(ids, Date.now() / 1000);
  },

  async setPinnedMany(ids, pinned) {
    await delay();
    let changed = 0;
    for (const item of rows) {
      if (!ids.includes(item.id)) continue;
      item.is_pinned = pinned;
      item.pinned_at = pinned ? Date.now() / 1000 : null;
      changed += 1;
    }
    return changed;
  },

  async trash() {
    await delay(20);
    return trashRows.map(({ item }) => ({ ...item, tags: [...item.tags], collection_ids: [...item.collection_ids] }));
  },

  async restore(ids) {
    await delay();
    let restored = 0;
    const back: ClipItem[] = [];
    trashRows = trashRows.filter((entry) => {
      if (!ids.includes(entry.item.id)) return true;
      back.push(entry.item);
      restored += 1;
      return false;
    });
    rows = [...rows, ...back];
    return restored;
  },

  async purgeTrash() {
    await delay();
    const count = trashRows.length;
    trashRows = [];
    return count;
  },

  // ---- M12.6 片段 ----
  async snippets() {
    await delay(20);
    return [...snippets].sort((a, b) => a.created_at - b.created_at).map((snippet) => ({ ...snippet }));
  },

  async saveSnippet(input: ClipSnippetInput) {
    await delay();
    const name = input.name.trim();
    const body = input.body;
    if (!name || name.length > 60 || !body.trim() || body.length > 1024 * 1024) return null;
    const now = Date.now() / 1000;
    if (input.id) {
      const found = snippets.find((snippet) => snippet.id === input.id);
      if (!found) return null;
      found.name = name;
      found.body = body;
      found.updated_at = now;
      return { ...found };
    }
    const created: ClipSnippet = {
      id: `snip-${Date.now().toString(36)}-${snippets.length + 1}`,
      name,
      body,
      created_at: now,
      updated_at: now,
      use_count: 0,
    };
    snippets.push(created);
    return { ...created };
  },

  async deleteSnippet(id) {
    await delay();
    const before = snippets.length;
    snippets = snippets.filter((snippet) => snippet.id !== id);
    return snippets.length !== before;
  },

  async renderTemplate(body) {
    return renderTemplate(body, new Date());
  },

  async pasteSnippet(id, mode): Promise<ClipPasteResult> {
    await delay(80);
    const found = snippets.find((snippet) => snippet.id === id);
    if (!found) return { outcome: "failed", message: "片段不存在", target_bundle_id: null };
    const rendered = renderTemplate(found.body, new Date());
    found.use_count += 1;
    const head = rendered.replace(/\s+/g, " ").slice(0, 24);
    if (mode === "copy") {
      return { outcome: "copied_only", message: `已复制片段「${found.name}」：${head}`, target_bundle_id: null };
    }
    if (NO_AX) {
      return { outcome: "copied_only", message: "内容已复制，请手动粘贴", target_bundle_id: null };
    }
    return {
      outcome: "pasted",
      message: `已粘贴片段「${found.name}」：${head}`,
      target_bundle_id: "com.apple.TextEdit",
    };
  },
};