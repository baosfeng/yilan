/// 快捷键的纯逻辑：格式化、归一、从键盘事件取值。录制控件只负责交互。
import type { Hotkey } from "./types";

export const MODIFIER_ORDER = ["ctrl", "alt", "shift", "meta"] as const;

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
  return key.length === 1 ? key.toUpperCase() : key.toUpperCase();
}

/// 展示串固定「⌃⌥⇧⌘ + 键」，与老仓 `SettingsHotkeyField` 的顺序一致。
export function formatHotkey(hotkey: Hotkey): string {
  if (!hotkey.key) return "未设置";
  const mods = MODIFIER_ORDER.filter((mod) => hotkey.modifiers.includes(mod))
    .map((mod) => GLYPHS[mod])
    .join("");
  return `${mods}${keyLabel(hotkey.key)}`;
}

export function sameHotkey(a: Hotkey, b: Hotkey): boolean {
  return a.key.toLowerCase() === b.key.toLowerCase() &&
    MODIFIER_ORDER.filter((mod) => a.modifiers.includes(mod)).join("+") ===
      MODIFIER_ORDER.filter((mod) => b.modifiers.includes(mod)).join("+");
}

/// 归一：修饰键去重排序；纯字母/数字没有修饰键时无效（否则会吞掉全局输入）；F1–F20 可单独用。
export function normalizeHotkey(modifiers: string[], key: string): Hotkey | null {
  const lower = key.toLowerCase();
  if (!lower || (MODIFIER_ORDER as readonly string[]).includes(lower)) return null;
  const unique = MODIFIER_ORDER.filter((mod) => modifiers.includes(mod));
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
export function parseChord(chord: string): Hotkey {
  const parts = chord.toLowerCase().split("+").map((part) => part.trim()).filter(Boolean);
  if (parts.length === 0) return { modifiers: [], key: "" };
  const key = parts.pop() as string;
  return { modifiers: MODIFIER_ORDER.filter((mod) => parts.includes(mod)), key };
}

export function formatChord(hotkey: Hotkey): string {
  const mods = MODIFIER_ORDER.filter((mod) => hotkey.modifiers.includes(mod));
  return [...mods, hotkey.key.toLowerCase()].join("+");
}
