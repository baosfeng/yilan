/// DEV 模式内存 mock：只在 Vite dev 且非 Tauri 宿主时启用（见 ../mock.ts 的 isMockMode）。
/// 覆盖 5 条文本（url/code/json/plain/command）、2 条图片、1 条文件、1 条收藏、栈 3 条。
/// URL 开关：?clip=empty 空态；?clip=noax 无辅助功能权限（粘贴降级为「仅复制」）。
import type {
  ClipItem,
  ClipPasteResult,
  ClipSettings,
  ClipStack,
  ClipStatus,
  ClipboardPort,
} from "./types";

const params = new URLSearchParams(typeof location === "undefined" ? "" : location.search);
const MODE = params.get("clip");
const EMPTY = MODE === "empty";
const NO_AX = MODE === "noax";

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

const seed: ClipItem[] = [
  {
    id: "clip-01", kind: "text", text_kind: "url",
    text: "https://github.com/yilan/app/releases/tag/v0.2.0",
    preview: "https://github.com/yilan/app/releases/tag/v0.2.0",
    image_path: null, thumb_path: null, image_width: null, image_height: null,
    content_hash: "9f1c0a", source_bundle_id: "com.apple.Safari", source_app_name: "Safari",
    copy_count: 2, is_pinned: true, created_at: NOW - 150, pinned_at: NOW - 90,
    stack_position: null, truncated: false,
  },
  {
    id: "clip-02", kind: "text", text_kind: "command",
    text: "pnpm --dir ui check && pnpm --dir ui build",
    preview: "pnpm --dir ui check && pnpm --dir ui build",
    image_path: null, thumb_path: null, image_width: null, image_height: null,
    content_hash: "4b7e21", source_bundle_id: "com.apple.Terminal", source_app_name: "Terminal",
    copy_count: 5, is_pinned: false, created_at: NOW - 45, pinned_at: null,
    stack_position: null, truncated: false,
  },
  {
    id: "clip-03", kind: "text", text_kind: "json",
    text: `{\n  "capture_mode": "polling",\n  "paused": false,\n  "max_items": 500,\n  "retention_days": 30\n}`,
    preview: `{"capture_mode":"polling","paused":false,"max_items":500}`,
    image_path: null, thumb_path: null, image_width: null, image_height: null,
    content_hash: "c3a809", source_bundle_id: "com.apple.Terminal", source_app_name: "Terminal",
    copy_count: 1, is_pinned: false, created_at: NOW - 300, pinned_at: null,
    stack_position: null, truncated: false,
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
  },
  {
    id: "clip-05", kind: "text", text_kind: "plain",
    text: "M3 剪贴板前端验收清单：页头条数/上限、类型过滤、卡片流、底部常驻详情区（102pt）、Paste Stack、键盘导航、空态与降级。面板外框固定 520×620，内容区滚动不为详情区让位。",
    preview: "M3 剪贴板前端验收清单：页头条数/上限、类型过滤、卡片流、底部常驻详情区…",
    image_path: null, thumb_path: null, image_width: null, image_height: null,
    content_hash: "e7b402", source_bundle_id: "com.apple.Notes", source_app_name: "备忘录",
    copy_count: 3, is_pinned: false, created_at: NOW - 1800, pinned_at: null,
    stack_position: null, truncated: false,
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
    stack_position: null, truncated: false,
  },
];

let rows: ClipItem[] = EMPTY ? [] : seed.map((item) => ({ ...item }));
/// 栈顺序：队首为 1，与 stack_position 一一对应。
let stackIds: string[] = EMPTY ? [] : ["clip-01", "clip-02", "clip-03"];

const SETTINGS: ClipSettings = {
  capture_mode: "polling",
  max_items: 500,
  retention_days: 30,
  max_bytes: 104857600,
  ignored_bundle_ids: [],
  hotkey: { modifiers: ["alt", "meta"], key: "v" },
};

function delay(ms = 50): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

/// stack_position 只由栈顺序派生，避免两处状态各写一份。
function decorate(item: ClipItem): ClipItem {
  const index = stackIds.indexOf(item.id);
  return { ...item, stack_position: index >= 0 ? index + 1 : null };
}

/// 与后端同口径：收藏优先（pinned_at 倒序）→ 创建时间倒序。
function sorted(items: ClipItem[]): ClipItem[] {
  return [...items].sort((a, b) => {
    if (a.is_pinned !== b.is_pinned) return a.is_pinned ? -1 : 1;
    if (a.is_pinned && b.is_pinned) {
      const diff = (b.pinned_at ?? 0) - (a.pinned_at ?? 0);
      if (diff !== 0) return diff;
    }
    return b.created_at - a.created_at;
  });
}

function matches(item: ClipItem, query: string): boolean {
  const needle = query.trim().toLowerCase();
  if (needle === "") return true;
  const haystack = [item.preview, item.text, item.source_app_name]
    .filter((part): part is string => typeof part === "string")
    .join("\n")
    .toLowerCase();
  return haystack.includes(needle);
}

function stackSnapshot(): ClipStack {
  return { ordered_ids: [...stackIds], total: stackIds.length };
}

export const mockClipboard: ClipboardPort = {
  async list(kind, limit, offset) {
    await delay();
    const kindRows = kind === "all" ? rows : rows.filter((item) => item.kind === kind);
    return sorted(kindRows).slice(Math.max(0, offset), Math.max(0, offset) + Math.max(0, limit)).map(decorate);
  },

  async search(query, kind, limit) {
    await delay(80);
    const kindRows = kind === "all" ? rows : rows.filter((item) => item.kind === kind);
    return sorted(kindRows.filter((item) => matches(item, query))).slice(0, Math.max(0, limit)).map(decorate);
  },

  async remove(id) {
    await delay();
    const before = rows.length;
    rows = rows.filter((item) => item.id !== id);
    stackIds = stackIds.filter((stackId) => stackId !== id);
    return rows.length !== before;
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

  async paste(id, mode): Promise<ClipPasteResult> {
    await delay(80);
    const item = rows.find((row) => row.id === id);
    if (!item) return { outcome: "failed", message: "条目已不存在", target_bundle_id: null };
    if (mode === "copy") return { outcome: "copied_only", message: "已复制到剪贴板", target_bundle_id: null };
    if (NO_AX) {
      return { outcome: "copied_only", message: "内容已复制，请手动粘贴", target_bundle_id: null };
    }
    return { outcome: "pasted", message: "已粘贴到 TextEdit", target_bundle_id: "com.apple.TextEdit" };
  },

  async status(): Promise<ClipStatus> {
    await delay(20);
    return {
      running: true,
      paused: false,
      paused_until: 0,
      capture_mode: "polling",
      db_ready: true,
      item_count: rows.length,
      capacity_bytes: 104857600,
      image_dir_bytes: rows.some((item) => item.kind === "image") ? 8388608 : 0,
      accessibility: !NO_AX,
      clipboard_access: "ok",
    };
  },

  async settings() {
    await delay(20);
    return { ...SETTINGS, hotkey: { ...SETTINGS.hotkey } };
  },

  async thumbnail(id) {
    await delay(10);
    return rows.find((item) => item.id === id)?.thumb_path ?? null;
  },
};
