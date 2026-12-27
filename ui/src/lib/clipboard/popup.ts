/// 剪贴板底部弹出条的纯逻辑（M21）：展示口径、滚轮步进、搜索高亮与片段占位符。
/// 不碰 DOM / Svelte，可直接被 node --test 覆盖。
import type { ClipItem, ClipPinTo, ClipSortMode, ClipTextKind, SearchMode } from "./types";
import { renderTemplate } from "./template.ts";

export type CardKind = "text" | "code" | "link" | "image" | "file" | "secret";
export type TypeFilter = "all" | "text" | "link" | "image" | "file";
export type PopupSort = "recent" | "first" | "copies";

export const MODE_LABEL: Record<SearchMode, string> = {
  mixed: "混合",
  exact: "精确",
  fuzzy: "模糊",
  regex: "正则",
};
export const MODE_ORDER: SearchMode[] = ["mixed", "exact", "fuzzy", "regex"];

export function nextSearchMode(mode: SearchMode): SearchMode {
  const index = MODE_ORDER.indexOf(mode);
  return MODE_ORDER[(index + 1) % MODE_ORDER.length];
}

const LINK_KINDS = new Set<ClipTextKind>(["url"]);
const CODE_KINDS = new Set<ClipTextKind>(["json", "command"]);

export function cardKind(item: Pick<ClipItem, "kind" | "text_kind" | "secret">): CardKind {
  if (item.secret) return "secret";
  if (item.kind === "image") return "image";
  if (item.kind === "file") return "file";
  const kind = item.text_kind ?? "plain";
  if (LINK_KINDS.has(kind)) return "link";
  if (CODE_KINDS.has(kind)) return "code";
  return "text";
}

export function typeOf(item: Pick<ClipItem, "kind" | "text_kind" | "secret">): Exclude<TypeFilter, "all"> {
  const kind = cardKind(item);
  if (kind === "link") return "link";
  if (kind === "image") return "image";
  if (kind === "file") return "file";
  return "text";
}

export function matchesType(item: ClipItem, filter: TypeFilter): boolean {
  return filter === "all" || typeOf(item) === filter;
}

export function typeLabel(item: Pick<ClipItem, "kind" | "text_kind" | "secret">): string {
  if (item.secret) return "敏感";
  if (item.kind === "image") return "图片";
  if (item.kind === "file") return "文件";
  switch (item.text_kind) {
    case "url": return "链接";
    case "email": return "邮箱";
    case "color": return "颜色";
    case "json": return "JSON";
    case "command": return "命令";
    default: return "文本";
  }
}

/// 来源 App → 原型卡片色条/图标类名（未知来源回落通用样式）。
export function appKey(item: Pick<ClipItem, "source_app_name" | "source_bundle_id">): string {
  const hay = `${item.source_app_name ?? ""} ${item.source_bundle_id ?? ""}`.toLowerCase();
  if (/terminal|iterm|终端|warp/.test(hay)) return "terminal";
  if (/safari/.test(hay)) return "safari";
  if (/notes|备忘录/.test(hay)) return "notes";
  if (/screenshot|截图|capture|snip/.test(hay)) return "capture";
  if (/finder|访达/.test(hay)) return "finder";
  if (/preview|预览/.test(hay)) return "preview";
  if (/vscode|vs code|code|cursor|编辑器/.test(hay)) return "vscode";
  if (/figma/.test(hay)) return "figma";
  if (/chrome|edge|arc|browser|浏览器|firefox/.test(hay)) return "safari";
  return "generic";
}

export function appLetter(item: Pick<ClipItem, "source_app_name">): string {
  const name = item.source_app_name?.trim();
  return name ? Array.from(name)[0].toUpperCase() : "—";
}

export function sourceName(item: Pick<ClipItem, "source_app_name">): string {
  const name = item.source_app_name?.trim();
  return name || "—";
}

export function formatRelativeTime(createdAtSec: number, nowMs = Date.now()): string {
  if (!Number.isFinite(createdAtSec) || createdAtSec <= 0) return "—";
  const diff = Math.max(0, nowMs / 1000 - createdAtSec);
  if (diff < 60) return `${Math.floor(diff)} 秒前`;
  if (diff < 3600) return `${Math.floor(diff / 60)} 分钟前`;
  if (diff < 86400) return `${Math.floor(diff / 3600)} 小时前`;
  if (diff < 86400 * 30) return `${Math.floor(diff / 86400)} 天前`;
  const date = new Date(createdAtSec * 1000);
  return `${date.getMonth() + 1} 月 ${date.getDate()} 日`;
}

export function formatBytes(bytes: number | null | undefined): string {
  if (bytes === null || bytes === undefined || !Number.isFinite(bytes) || bytes < 0) return "—";
  if (bytes < 1024) return `${bytes} B`;
  const units = ["KB", "MB", "GB"];
  let value = bytes / 1024;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return `${value >= 10 ? Math.round(value) : value.toFixed(1)} ${units[unit]}`;
}

export function filePaths(item: Pick<ClipItem, "kind" | "text">): string[] {
  if (item.kind !== "file") return [];
  return (item.text ?? "").split(/\r?\n/).map((line) => line.trim()).filter(Boolean);
}

export function fileName(item: Pick<ClipItem, "kind" | "text" | "preview">): string {
  const paths = filePaths(item);
  if (paths.length > 0) {
    const parts = paths[0].split(/[\\/]/);
    return parts[parts.length - 1] || paths[0];
  }
  return item.preview || "—";
}

export function fileSub(item: Pick<ClipItem, "kind" | "text">): string {
  const paths = filePaths(item);
  return paths.length > 1 ? `共 ${paths.length} 个文件` : "";
}

export function metaText(item: ClipItem): string {
  if (item.kind === "image") {
    if (item.image_width && item.image_height) {
      const size = formatBytes(item.size_bytes);
      return size === "—" ? `${item.image_width} × ${item.image_height}` : `${item.image_width} × ${item.image_height} · ${size}`;
    }
    return formatBytes(item.size_bytes);
  }
  if (item.kind === "file") {
    const count = filePaths(item).length;
    return count > 1 ? `${count} 个文件` : formatBytes(item.size_bytes);
  }
  if (item.secret) return "敏感内容";
  const chars = Array.from(item.text ?? item.preview ?? "").length;
  return `${chars} 字符`;
}

export function dimsText(item: Pick<ClipItem, "image_width" | "image_height">): string {
  if (!item.image_width || !item.image_height) return "";
  return `${item.image_width}×${item.image_height}`;
}

/// 命中高亮：按 Unicode 标量下标返回最多 max 段（与 core highlight_ranges 同口径的展示层）。
export function highlightRanges(
  text: string,
  terms: readonly string[],
  max = 2,
): [number, number][] {
  const chars = Array.from(text);
  if (chars.length === 0 || terms.length === 0) return [];
  const lower = chars.map((ch) => ch.toLowerCase()).join("");
  // 先按码点建立小写串的码点下标映射（toLowerCase 可能改变长度，这里用逐码点拼接后重扫）。
  const ranges: [number, number][] = [];
  for (const raw of terms) {
    const term = Array.from(raw.toLowerCase());
    if (term.length === 0) continue;
    let from = 0;
    while (ranges.length < max) {
      const at = findScalar(lower, term, from);
      if (at < 0) break;
      const end = at + term.length;
      const clash = ranges.some(([a, b]) => at < b && end > a);
      if (!clash) {
        ranges.push([at, end]);
        break;
      }
      from = at + 1;
    }
  }
  return ranges.sort((a, b) => a[0] - b[0]);
}

/// 在小写码点串里从 from 开始找 term 的下标；按码点而非 UTF-16 单元计数。
function findScalar(hay: string, term: string[], from: number): number {
  const hayChars = Array.from(hay);
  const needle = term.join("");
  for (let i = from; i + term.length <= hayChars.length; i += 1) {
    if (hayChars.slice(i, i + term.length).join("") === needle) return i;
  }
  return -1;
}

/// 查询词按空白分词 AND（大小写不敏感）。
export function queryTerms(query: string): string[] {
  return query.trim().toLowerCase().split(/\s+/).filter(Boolean);
}

export function matchesName(name: string | null | undefined, query: string): boolean {
  const terms = queryTerms(query);
  if (!name || terms.length === 0) return false;
  const hay = name.toLowerCase();
  return terms.every((term) => hay.includes(term));
}

/// 弹窗列表排序（M24 D11）：收藏组按 pinTo 置顶或置底；搜索态（relevance）保持后端相关度顺序，与页面一致。
export function applySort(
  items: ClipItem[],
  sort: PopupSort,
  pinTo: ClipPinTo = "top",
  relevance = false,
): ClipItem[] {
  const next = [...items];
  if (relevance) return next;
  if (sort === "copies") {
    next.sort((a, b) => b.copy_count - a.copy_count || b.created_at - a.created_at);
  } else if (sort === "first") {
    next.sort((a, b) => a.created_at - b.created_at);
  }
  const direction = pinTo === "bottom" ? 1 : -1;
  // 稳定排序：只把收藏组整体放到最前 / 最后，组内保持所选排序或传入顺序。
  next.sort((a, b) => (a.is_pinned === b.is_pinned ? 0 : (a.is_pinned ? 1 : -1) * direction));
  return next;
}

/// 粘贴后是否保持打开（M24 D7）：设置 clipboard.pasteKeepOpen 开启，或粘贴栈显式 keepOpen（栈行为不变）。
export function shouldKeepOpenAfterPaste(setting: boolean | null | undefined, explicitKeepOpen = false): boolean {
  return explicitKeepOpen || setting === true;
}

/// PageUp / PageDown 步长（M24 D9）：±5 条并夹在首尾；无选中时向下落到首项、向上落到末项。
export const PAGE_STEP = 5;
export function pagedIndex(current: number, length: number, direction: 1 | -1): number {
  if (length <= 0) return -1;
  if (current < 0) return direction > 0 ? 0 : length - 1;
  return Math.max(0, Math.min(length - 1, current + direction * PAGE_STEP));
}

/// 收藏 / 取消收藏 toast 统一口径（M24 D11）：两界面共用，说明按「置顶项位置」重排的落点。
export function favToast(pinned: boolean, pinTo: ClipPinTo | undefined): string {
  if (!pinned) return "已取消收藏";
  return pinTo === "bottom" ? "已收藏 · 已置底" : "已收藏 · 已置顶";
}

export function sortToSetting(sort: PopupSort): ClipSortMode {
  if (sort === "first") return "firstCopiedAt";
  if (sort === "copies") return "numberOfCopies";
  return "lastCopiedAt";
}

/// 滚轮 / 触摸板 = 移动选中（CONTRACT §5）：方向取 |dx|/|dy| 较大者，累积约 40px 步进 1 张，
/// 90ms 冷却；到首尾的钳制由调用方做。`feed` 在冷却期内不步进，调用方在冷却结束时 `flush`。
export class WheelStepper {
  private acc = 0;
  private dir = 0;
  private lastStep = Number.NEGATIVE_INFINITY;

  reset(): void {
    this.acc = 0;
    this.dir = 0;
    this.lastStep = Number.NEGATIVE_INFINITY;
  }

  feed(deltaX: number, deltaY: number, now: number): -1 | 0 | 1 {
    const d = Math.abs(deltaX) > Math.abs(deltaY) ? deltaX : deltaY;
    if (!d || !Number.isFinite(d)) return 0;
    const dir = d > 0 ? 1 : -1;
    if (dir !== this.dir) {
      this.dir = dir;
      this.acc = 0;
    }
    this.acc += Math.abs(d);
    if (this.acc < 40) return 0;
    if (now - this.lastStep < 90) {
      this.acc = Math.min(this.acc, 70);
      return 0;
    }
    return this.take(now);
  }

  /// 冷却计时器到点：若累积仍达阈值则补发一次步进。
  flush(now: number): -1 | 0 | 1 {
    if (this.acc < 40) return 0;
    if (now - this.lastStep < 90) return 0;
    return this.take(now);
  }

  pending(): boolean {
    return this.acc >= 40;
  }

  private take(now: number): -1 | 1 {
    const dir = this.dir > 0 ? 1 : -1;
    this.acc = 0;
    this.lastStep = now;
    return dir;
  }
}

/// 片段占位符：`{{token}}`，去重（大小写不敏感）并按出现顺序；最多 3 个可填字段。
export function placeholderTokens(body: string): string[] {
  const seen = new Set<string>();
  const tokens: string[] = [];
  for (const match of body.matchAll(/\{\{\s*([^{}]+?)\s*\}\}/g)) {
    const token = match[1].trim();
    const key = token.toLowerCase();
    if (!token || seen.has(key)) continue;
    seen.add(key);
    tokens.push(token);
  }
  return tokens;
}

const BUILTIN_TOKENS = new Set(["date", "time", "datetime", "timestamp", "weekday"]);

export function isBuiltinToken(token: string): boolean {
  return BUILTIN_TOKENS.has(token.trim().toLowerCase());
}

/// 占位符默认值：内置日期类按当前时间渲染，自定义占位符留空由用户填写。
export function defaultFillValues(tokens: readonly string[], now: Date = new Date()): Record<string, string> {
  const values: Record<string, string> = {};
  for (const token of tokens) {
    values[token] = isBuiltinToken(token) ? renderTemplate(`{{${token}}}`, now) : "";
  }
  return values;
}

/// 用填写值替换占位符（大小写不敏感），剩余内置占位符再按当前时间渲染。
export function renderWithValues(
  body: string,
  values: Record<string, string>,
  now: Date = new Date(),
): string {
  const lookup = new Map<string, string>();
  for (const [token, value] of Object.entries(values)) lookup.set(token.trim().toLowerCase(), value);
  const replaced = body.replace(/\{\{\s*([^{}]+?)\s*\}\}/g, (whole, raw: string) => {
    const key = raw.trim().toLowerCase();
    return lookup.has(key) ? (lookup.get(key) as string) : whole;
  });
  return renderTemplate(replaced, now);
}
