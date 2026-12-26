/// 快捷键的纯逻辑：格式化、归一、从键盘事件取值。录制控件只负责交互。
import type { Hotkey, SnipHotkeyStatus, SnipHotkeys } from "./types";

export const MODIFIER_ORDER = ["ctrl", "alt", "shift", "meta"] as const;

type Modifier = (typeof MODIFIER_ORDER)[number];

/// accelerator 里同一修饰键的常见写法（control / option / command 与符号）统一成 Hotkey 的键名。
const MODIFIER_ALIASES: Record<string, Modifier> = {
  ctrl: "ctrl",
  control: "ctrl",
  ctl: "ctrl",
  "⌃": "ctrl",
  alt: "alt",
  option: "alt",
  opt: "alt",
  "⌥": "alt",
  shift: "shift",
  "⇧": "shift",
  meta: "meta",
  cmd: "meta",
  command: "meta",
  // 与后端 HotkeySpec 的修饰键白名单对齐（super 等价 meta）；fn 不是可注册修饰键，不在此白名单内。
  super: "meta",
  "⌘": "meta",
};

function modifierOf(raw: string): Modifier | null {
  const trimmed = raw.trim();
  return MODIFIER_ALIASES[trimmed] ?? MODIFIER_ALIASES[trimmed.toLowerCase()] ?? null;
}

function canonicalModifiers(modifiers: readonly string[]): Modifier[] {
  const normalized = modifiers.map(modifierOf).filter((mod): mod is Modifier => mod !== null);
  return MODIFIER_ORDER.filter((mod) => normalized.includes(mod));
}

const GLYPHS: Record<string, string> = { ctrl: "⌃", alt: "⌥", shift: "⇧", meta: "⌘" };

const KEY_LABELS: Record<string, string> = {
  space: "空格",
  enter: "↩",
  tab: "⇥",
  escape: "⎋",
  backspace: "⌫",
  delete: "⌦",
  arrowup: "↑",
  arrowdown: "↓",
  arrowleft: "←",
  arrowright: "→",
  pageup: "⇞",
  pagedown: "⇟",
  home: "↖",
  end: "↘",
};

export function keyLabel(key: string): string {
  const lower = key.toLowerCase();
  if (KEY_LABELS[lower]) return KEY_LABELS[lower];
  return key.toUpperCase();
}

/// 展示串固定「⌃⌥⇧⌘ + 键」，与老仓 `SettingsHotkeyField` 的顺序一致。
export function formatHotkey(hotkey: Hotkey): string {
  if (!hotkey.key) return "未设置";
  const mods = canonicalModifiers(hotkey.modifiers)
    .map((mod) => GLYPHS[mod])
    .join("");
  return `${mods}${keyLabel(hotkey.key)}`;
}

export function sameHotkey(a: Hotkey, b: Hotkey): boolean {
  return a.key.toLowerCase() === b.key.toLowerCase() &&
    canonicalModifiers(a.modifiers).join("+") === canonicalModifiers(b.modifiers).join("+");
}

/// 归一：修饰键去重排序；纯字母/数字没有修饰键时无效（否则会吞掉全局输入）；F1–F20 可单独用。
export function normalizeHotkey(modifiers: string[], key: string): Hotkey | null {
  const lower = key.toLowerCase();
  if (!lower || (MODIFIER_ORDER as readonly string[]).includes(lower)) return null;
  const unique = canonicalModifiers(modifiers);
  const isFunction = /^f\d{1,2}$/.test(lower);
  if (unique.length === 0 && !isFunction) return null;
  return { modifiers: [...unique], key: lower };
}

export function hotkeyFromEvent(event: KeyboardEvent): Hotkey | null {
  const raw = hotkeyPartsFromEvent(event);
  return normalizeHotkey(raw.modifiers, raw.key);
}

/// 从键盘事件原样取修饰键（白名单四键）与主键；不归一，供录制器按目标能力给出具体提示。
export function hotkeyPartsFromEvent(event: KeyboardEvent): Hotkey {
  const modifiers: string[] = [];
  if (event.ctrlKey) modifiers.push("ctrl");
  if (event.altKey) modifiers.push("alt");
  if (event.shiftKey) modifiers.push("shift");
  if (event.metaKey) modifiers.push("meta");
  return { modifiers, key: event.key };
}

/// 热键目标：截图六键与剪贴板呼出键的后端可注册范围不同（见 desktop snip/hotkey.rs 与 clipboard/hotkey.rs）。
export type HotkeyTarget = "snip" | "clipboard";

const ALNUM_KEY = /^[a-z0-9]$/;
const FUNCTION_KEY = /^f(?:[1-9]|1\d|20)$/;
const FUNCTION_SHAPED = /^f\d{1,2}$/;

/// 按后端能力校验键位：通过返回 null，否则返回即时提示。
/// 截图 = 字母 / 数字 + 至少一个修饰键，或 F1–F20（可单独）；剪贴板 = 只支持字母 / 数字 + 至少一个修饰键（不支持 F 键）。
export function validateHotkey(hotkey: Hotkey, target: HotkeyTarget): string | null {
  const key = hotkey.key.toLowerCase();
  const modifiers = canonicalModifiers(hotkey.modifiers);
  if (!key) return "请按下一个按键";
  if (target === "clipboard") {
    if (FUNCTION_KEY.test(key) || FUNCTION_SHAPED.test(key)) return "剪贴板快捷键不支持 F 键，请用字母 / 数字 + 修饰键";
    if (!ALNUM_KEY.test(key)) return "剪贴板快捷键只支持字母 / 数字键";
    if (modifiers.length === 0) return "需要至少一个修饰键：⌘ ⌥ ⌃ ⇧";
    return null;
  }
  if (ALNUM_KEY.test(key)) {
    return modifiers.length > 0 ? null : "需要至少一个修饰键（⌘ ⌥ ⌃ ⇧），或单独使用 F1–F20";
  }
  if (FUNCTION_KEY.test(key)) return null;
  if (FUNCTION_SHAPED.test(key)) return "截图快捷键只支持 F1–F20";
  return "截图快捷键只支持字母、数字或 F1–F20";
}

export interface HotkeyStateEcho {
  tone: "ok" | "warn" | "error";
  /// 后端状态码原样（未知为空串归一成 unknown），便于 DOM data-state 与测试断言。
  code: string;
  label: string;
  detail: string;
}

const HOTKEY_STATE_LABELS: Record<string, string> = {
  ok: "已注册",
  occupied: "被占用",
  duplicate: "重复",
  invalid: "无效",
  unsupported: "不支持",
};

/// 把后端 ClipStatus 的 hotkey_state / hotkey_reason 翻成设置页可展示的一行；未知状态不猜成成功。
export function hotkeyStateEcho(state: string | null | undefined, reason?: string | null): HotkeyStateEcho {
  const code = (state ?? "").trim().toLowerCase();
  const label = HOTKEY_STATE_LABELS[code];
  if (!label) return { tone: "warn", code: "unknown", label: "状态未知", detail: reason?.trim() || "尚未读取到注册结果" };
  if (code === "ok") return { tone: "ok", code, label, detail: reason?.trim() ?? "" };
  const fallback = code === "occupied" ? "可能被其他应用占用，未注册"
    : code === "duplicate" ? "与其它快捷键重复，未注册"
    : code === "invalid" ? "键位无效，未注册"
    : "该按键不受支持，未注册";
  return { tone: "error", code, label, detail: reason?.trim() || fallback };
}

export type SnipHotkeyLoad = "loading" | "ready" | "error";

export interface SnipHotkeySummary {
  state: "loading" | "ok" | "error";
  meta: string;
  broken: SnipHotkeyStatus[];
}

/// 截图热键卡片三态汇总：六个动作的状态都拿到才可能显示「已注册」；
/// 未加载、读取失败或回包不全一律「状态未知」，不把缺失当成功。
export function snipHotkeySummary(
  load: SnipHotkeyLoad,
  statuses: Record<string, SnipHotkeyStatus>,
  fields: readonly string[],
): SnipHotkeySummary {
  if (load === "loading") return { state: "loading", meta: "— · 状态读取中", broken: [] };
  if (load === "error") return { state: "error", meta: "— · 状态未知", broken: [] };
  if (fields.length === 0 || fields.some((field) => !statuses[field])) {
    return { state: "error", meta: "— · 状态未知", broken: [] };
  }
  const broken = fields.map((field) => statuses[field]).filter((status) => status.state !== "ok");
  if (broken.length === 0) return { state: "ok", meta: `${fields.length} 个 · 已注册`, broken };
  return { state: "ok", meta: `${fields.length} 个 · ${broken.length} 个未生效`, broken };
}
/// core 的截图热键是 accelerator 字符串（`ctrl+shift+s`）；这两个函数只做双向转换。
/// 解析兼容 control / option / command 等别名、任意大小写与修饰键顺序（INT-03 跨组比较靠它对齐）。
export function parseChord(chord: string): Hotkey {
  const parts = chord.toLowerCase().split("+").map((part) => part.trim()).filter(Boolean);
  if (parts.length === 0) return { modifiers: [], key: "" };
  const modifiers: Modifier[] = [];
  let key = "";
  for (const part of parts) {
    const modifier = modifierOf(part);
    if (modifier) modifiers.push(modifier);
    else key = part;
  }
  return { modifiers: MODIFIER_ORDER.filter((mod) => modifiers.includes(mod)), key };
}

export function formatChord(hotkey: Hotkey): string {
  const mods = canonicalModifiers(hotkey.modifiers);
  return [...mods, hotkey.key.toLowerCase()].join("+");
}

export type SnipHotkeyField = keyof SnipHotkeys;

export const SNIP_HOTKEY_FIELDS: readonly SnipHotkeyField[] = [
  "region",
  "window",
  "fullScreen",
  "scroll",
  "ocr",
  "pin",
];

export const SNIP_HOTKEY_LABELS: Record<SnipHotkeyField, string> = {
  region: "区域截图",
  window: "窗口截图",
  fullScreen: "全屏截图",
  scroll: "滚动截图",
  ocr: "识别文字",
  pin: "截图并贴图",
};

export interface HotkeyConflict {
  field: SnipHotkeyField;
  label: string;
  chord: string;
  display: string;
}

/// 跨组冲突（INT-03）：剪贴板呼出热键 vs 截图六键（accelerator 字符串）。
/// 两侧表示不同，统一解析/归一后比较；空键不参与比较。返回撞到的截图字段与可显示键位。
export function findHotkeyConflict(clipboard: Hotkey, snip: SnipHotkeys): HotkeyConflict | null {
  const target: Hotkey = {
    modifiers: canonicalModifiers(clipboard.modifiers),
    key: clipboard.key.trim().toLowerCase(),
  };
  if (!target.key) return null;
  for (const field of SNIP_HOTKEY_FIELDS) {
    const parsed = parseChord(snip[field] ?? "");
    if (!parsed.key || !sameHotkey(target, parsed)) continue;
    return { field, label: SNIP_HOTKEY_LABELS[field], chord: formatChord(parsed), display: formatHotkey(parsed) };
  }
  return null;
}
