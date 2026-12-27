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

/// 截图六键的默认 accelerator（与 core `SnipHotkeys::default` 同口径；空配置回落用）。
export const SNIP_HOTKEY_DEFAULTS: Record<SnipHotkeyField, string> = {
  region: "ctrl+shift+s",
  window: "ctrl+shift+w",
  fullScreen: "ctrl+shift+f",
  scroll: "ctrl+shift+l",
  ocr: "ctrl+shift+o",
  pin: "ctrl+shift+p",
};

/// 系统保留键原因表（M24 · D4）：与 core `crates/yilan-core/src/snip/hotkey_conflict.rs` 的
/// `RESERVED_KEYS` 同口径；core 单测 `ui_mirror_table_matches_core` 会对账，改表要两边同步。
export const RESERVED_HOTKEYS: Record<string, string> = {
  "meta+space": "macOS 系统保留：Spotlight 搜索（⌘Space）",
  "alt+meta+space": "macOS 系统保留：Finder 搜索（⌥⌘Space）",
  "shift+meta+3": "macOS 系统保留：截取整个屏幕（⌘⇧3）",
  "shift+meta+4": "macOS 系统保留：截取所选区域（⌘⇧4）",
  "shift+meta+5": "macOS 系统保留：打开「截屏」工具（⌘⇧5）",
  "ctrl+meta+q": "macOS 系统保留：锁定屏幕（⌃⌘Q）",
  "meta+tab": "macOS 系统保留：切换应用（⌘Tab）",
  "meta+h": "macOS 应用菜单键：隐藏一览（⌘H）",
  "meta+m": "macOS 应用菜单键：最小化窗口（⌘M）",
  "meta+q": "macOS 应用菜单键：退出一览（⌘Q）",
  "meta+w": "macOS 应用菜单键：关闭窗口（⌘W）",
  "meta+,": "macOS 应用菜单键：打开设置（⌘,）",
  "meta+z": "macOS 编辑菜单键：撤销（⌘Z）",
  "meta+x": "macOS 编辑菜单键：剪切（⌘X）",
  "meta+c": "macOS 编辑菜单键：拷贝（⌘C）",
  "meta+v": "macOS 编辑菜单键：粘贴（⌘V）",
  "meta+a": "macOS 编辑菜单键：全选（⌘A）",
  "meta+s": "macOS 文件菜单键：保存（⌘S）",
  "meta+f": "macOS 菜单键：查找（⌘F）",
  "meta+o": "macOS 文件菜单键：打开（⌘O）",
  "meta+p": "macOS 文件菜单键：打印（⌘P）",
  "meta+t": "macOS 文件菜单键：新建标签页（⌘T）",
  "meta+n": "macOS 文件菜单键：新建窗口（⌘N）",
  "meta+r": "macOS 菜单键：刷新（⌘R）",
};

/// 键名归一：空格 / Tab / 逗号的别名统一成保留键表里的写法（大小写不敏感）。
function canonicalKey(key: string): string {
  const lower = key.toLowerCase();
  if (lower === " " || lower === "space" || lower === "spacebar") return "space";
  if (lower === "comma") return ",";
  return lower;
}

/// 命中系统保留键时返回中文原因；否则 null。
export function reservedReason(hotkey: Hotkey): string | null {
  if (!hotkey.key) return null;
  const mods = canonicalModifiers(hotkey.modifiers).join("+");
  const key = canonicalKey(hotkey.key);
  const chord = mods ? `${mods}+${key}` : key;
  return RESERVED_HOTKEYS[chord] ?? null;
}

/// 从键盘事件判定保留键：Shift 会让 event.key 变成符号（⌘⇧3 是 #），按物理键码还原主键。
export function reservedReasonFromEvent(event: KeyboardEvent): string | null {
  const raw = hotkeyPartsFromEvent(event);
  const direct = reservedReason(raw);
  if (direct) return direct;
  const code = event.code ?? "";
  const digit = /^Digit([0-9])$/.exec(code);
  if (digit) return reservedReason({ modifiers: raw.modifiers, key: digit[1] });
  const letter = /^Key([A-Z])$/.exec(code);
  if (letter) return reservedReason({ modifiers: raw.modifiers, key: letter[1].toLowerCase() });
  if (code === "Space") return reservedReason({ modifiers: raw.modifiers, key: "space" });
  if (code === "Tab") return reservedReason({ modifiers: raw.modifiers, key: "tab" });
  if (code === "Comma") return reservedReason({ modifiers: raw.modifiers, key: "," });
  return null;
}

export type HotkeyGroup = "snip" | "clipboard";

const GROUP_LABELS: Record<HotkeyGroup, string> = { snip: "截图", clipboard: "剪贴板" };

/// 一个已配置热键槽位（录制器查重 / 冲突矩阵共用）。
export interface HotkeySlot {
  id: string;
  label: string;
  group: HotkeyGroup;
  hotkey: Hotkey;
}

export type HotkeyConflictKind = "duplicate" | "cross" | "reserved";

export interface HotkeyPeer {
  id: string;
  label: string;
  group: HotkeyGroup;
  display: string;
}

/// 全量冲突矩阵条目（镜像 core `HotkeyConflict`，camelCase 字段一一对应）。
export interface HotkeyMatrixConflict {
  kind: HotkeyConflictKind;
  id: string;
  label: string;
  group: HotkeyGroup;
  chord: string;
  display: string;
  reason: string;
  others: HotkeyPeer[];
}

interface MatrixEntry extends HotkeySlot {
  spec: Hotkey;
  chord: string;
  display: string;
}

/// 参与冲突比较的归一键位；空键返回 null（不参与比较）。
function matrixSpec(hotkey: Hotkey): Hotkey | null {
  const key = canonicalKey(hotkey.key.trim());
  if (!key) return null;
  return { modifiers: canonicalModifiers(hotkey.modifiers), key };
}

/// 由当前设置构造 7 个可配置热键（剪贴板呼出 + 截图 6 键；空截图键回落默认）。
export function configuredHotkeySlots(clipboard: Hotkey, snip: SnipHotkeys): HotkeySlot[] {
  const slots: HotkeySlot[] = [
    { id: "clipboard", label: "剪贴板呼出", group: "clipboard", hotkey: clipboard },
  ];
  for (const field of SNIP_HOTKEY_FIELDS) {
    const raw = (snip?.[field] ?? "").trim();
    slots.push({
      id: field,
      label: SNIP_HOTKEY_LABELS[field],
      group: "snip",
      hotkey: parseChord(raw || SNIP_HOTKEY_DEFAULTS[field]),
    });
  }
  return slots;
}

function peerOf(entry: MatrixEntry): HotkeyPeer {
  return { id: entry.id, label: entry.label, group: entry.group, display: entry.display };
}

/// 全量冲突矩阵（M24 · D4）：保留键 / 组内重复 / 跨组重复，每条点名涉及热键、键位与原因。
/// 与 core `conflict_matrix` 同口径（顺序：每个热键依次 reserved → duplicate → cross）。
export function hotkeyConflictMatrix(clipboard: Hotkey, snip: SnipHotkeys): HotkeyMatrixConflict[] {
  const entries: MatrixEntry[] = [];
  for (const slot of configuredHotkeySlots(clipboard, snip)) {
    const spec = matrixSpec(slot.hotkey);
    if (!spec) continue;
    entries.push({ ...slot, spec, chord: formatChord(spec), display: formatHotkey(spec) });
  }
  const conflicts: HotkeyMatrixConflict[] = [];
  for (let index = 0; index < entries.length; index += 1) {
    const entry = entries[index];
    const base = {
      id: entry.id, label: entry.label, group: entry.group, chord: entry.chord, display: entry.display,
    };
    const reserved = RESERVED_HOTKEYS[entry.chord];
    if (reserved) {
      conflicts.push({ kind: "reserved", ...base, reason: reserved, others: [] });
    }
    const same = entries.filter((other, otherIndex) =>
      otherIndex !== index && sameHotkey(other.spec, entry.spec) && other.group === entry.group);
    const cross = entries.filter((other, otherIndex) =>
      otherIndex !== index && sameHotkey(other.spec, entry.spec) && other.group !== entry.group);
    if (same.length > 0) {
      const names = same.map((other) => `「${other.label}」（${other.display}）`).join("、");
      conflicts.push({
        kind: "duplicate", ...base,
        reason: `与应用内热键冲突：与同组${names}重复`,
        others: same.map(peerOf),
      });
    }
    if (cross.length > 0) {
      const names = cross
        .map((other) => `${GROUP_LABELS[other.group]}「${other.label}」（${other.display}）`)
        .join("、");
      conflicts.push({
        kind: "cross", ...base,
        reason: `与应用内热键冲突：与${names}重复`,
        others: cross.map(peerOf),
      });
    }
  }
  return conflicts;
}

/// 录制器即时校验（M24 · D4）：系统保留键直接拒绝 → 后端能力 → 与其它已配置热键重复。
/// `others` 是除当前正在编辑的热键之外的槽位；通过与 core 同源的 TS 镜像做同步判定。
export function validateHotkeyChoice(
  hotkey: Hotkey,
  target: HotkeyTarget,
  others: readonly HotkeySlot[] = [],
): string | null {
  const reserved = reservedReason(hotkey);
  if (reserved) return `${reserved}，请换一个组合键`;
  const invalid = validateHotkey(hotkey, target);
  if (invalid) return invalid;
  const spec = matrixSpec(hotkey);
  if (!spec) return null;
  const peer = others.find((slot) => {
    const other = matrixSpec(slot.hotkey);
    return other !== null && sameHotkey(other, spec);
  });
  if (!peer) return null;
  return `与应用内热键冲突：${GROUP_LABELS[peer.group]}「${peer.label}」已使用 ${formatHotkey(peer.hotkey)}`;
}
