/// 快捷键的纯逻辑：格式化、归一、从键盘事件取值。录制控件只负责交互。
import type { Hotkey, SnipHotkeys } from "./types";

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
  const modifiers: string[] = [];
  if (event.ctrlKey) modifiers.push("ctrl");
  if (event.altKey) modifiers.push("alt");
  if (event.shiftKey) modifiers.push("shift");
  if (event.metaKey) modifiers.push("meta");
  return normalizeHotkey(modifiers, event.key);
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
