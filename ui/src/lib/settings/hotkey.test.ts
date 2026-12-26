import assert from "node:assert/strict";
import test from "node:test";
import {
  findHotkeyConflict,
  formatChord,
  formatHotkey,
  hotkeyStateEcho,
  normalizeHotkey,
  parseChord,
  sameHotkey,
  snipHotkeySummary,
  validateHotkey,
} from "./hotkey.ts";
import type { SnipHotkeyStatus } from "./types.ts";
import { defaultSettings } from "./defaults.ts";

test("格式化按 ⌃⌥⇧⌘ 顺序", () => {
  assert.equal(formatHotkey({ modifiers: ["meta", "alt"], key: "v" }), "⌥⌘V");
  assert.equal(formatHotkey({ modifiers: ["shift", "ctrl"], key: "s" }), "⌃⇧S");
  assert.equal(formatHotkey({ modifiers: [], key: "F5" }), "F5");
  assert.equal(formatHotkey({ modifiers: [], key: "" }), "未设置");
});

test("归一：无修饰键的字母无效，F 键可单独用", () => {
  assert.equal(normalizeHotkey([], "v"), null);
  assert.ok(normalizeHotkey([], "F5"));
  assert.deepEqual(normalizeHotkey(["meta", "alt", "meta"], "V"), { modifiers: ["alt", "meta"], key: "v" });
});

test("单个修饰键不算快捷键", () => {
  assert.equal(normalizeHotkey(["meta"], "Meta"), null);
});

test("core 的 accelerator 字符串互转（截图热键）", () => {
  assert.deepEqual(parseChord("ctrl+shift+s"), { modifiers: ["ctrl", "shift"], key: "s" });
  assert.deepEqual(parseChord("alt+meta+V"), { modifiers: ["alt", "meta"], key: "v" });
  assert.equal(formatChord(parseChord("shift+meta+p")), "shift+meta+p");
  assert.equal(formatChord({ modifiers: ["meta", "ctrl"], key: "K" }), "ctrl+meta+k");
  assert.deepEqual(parseChord(""), { modifiers: [], key: "" });
});

test("比较忽略修饰键顺序", () => {
  assert.ok(sameHotkey({ modifiers: ["meta", "alt"], key: "v" }, { modifiers: ["alt", "meta"], key: "V" }));
  assert.ok(!sameHotkey({ modifiers: ["meta"], key: "v" }, { modifiers: [], key: "v" }));
});

test("accelerator 别名与修饰键顺序对齐：control / option / command", () => {
  assert.deepEqual(parseChord("control+shift+S"), { modifiers: ["ctrl", "shift"], key: "s" });
  assert.deepEqual(parseChord("option+command+V"), { modifiers: ["alt", "meta"], key: "v" });
  assert.equal(formatChord(parseChord("option+control+shift+V")), "ctrl+alt+shift+v");
  assert.ok(sameHotkey({ modifiers: ["shift", "ctrl"], key: "S" }, parseChord("control+SHIFT+s")));
});

test("跨组冲突：默认键不冲突；剪贴板键撞到截图字段时返回字段与显示串", () => {
  const defaults = defaultSettings();
  assert.equal(findHotkeyConflict(defaults.clipboard.hotkey, defaults.snip.hotkey), null);
  const hit = findHotkeyConflict({ modifiers: ["ctrl", "shift"], key: "s" }, defaults.snip.hotkey);
  assert.deepEqual(hit, { field: "region", label: "区域截图", chord: "ctrl+shift+s", display: "⌃⇧S" });
  const pin = findHotkeyConflict({ modifiers: ["shift", "ctrl"], key: "P" }, defaults.snip.hotkey);
  assert.deepEqual(pin, { field: "pin", label: "截图并贴图", chord: "ctrl+shift+p", display: "⌃⇧P" });
});

test("跨组冲突：忽略修饰键顺序 / 大小写 / control 别名，修饰键不同不算冲突", () => {
  const snip = { ...defaultSettings().snip.hotkey, region: "Control+SHIFT+s", window: "option+cmd+k" };
  const byAlias = findHotkeyConflict({ modifiers: ["shift", "ctrl"], key: "S" }, snip);
  assert.equal(byAlias?.field, "region");
  assert.equal(findHotkeyConflict({ modifiers: ["control", "shift"], key: "s" }, snip)?.field, "region");
  const standard = findHotkeyConflict({ modifiers: ["meta", "alt"], key: "k" }, snip);
  assert.equal(standard?.field, "window");
  assert.equal(standard?.display, "⌥⌘K");
  assert.equal(findHotkeyConflict({ modifiers: ["shift"], key: "s" }, snip), null);
  assert.equal(findHotkeyConflict({ modifiers: ["ctrl", "shift", "alt"], key: "s" }, snip), null);
});

test("跨组冲突：空键 / 未设置的截图键不参与比较", () => {
  const snip = { ...defaultSettings().snip.hotkey, region: "", window: "alt+meta+v" };
  assert.equal(findHotkeyConflict({ modifiers: [], key: "" }, snip), null);
  assert.equal(findHotkeyConflict({ modifiers: ["alt", "meta"], key: "v" }, snip)?.field, "window");
  assert.equal(findHotkeyConflict({ modifiers: ["ctrl", "shift"], key: "s" }, snip), null);
});

test("截图键位能力：字母/数字需修饰键，F1–F20 可单独，其余键拒绝", () => {
  assert.equal(validateHotkey({ modifiers: ["ctrl", "shift"], key: "S" }, "snip"), null);
  assert.equal(validateHotkey({ modifiers: ["alt", "meta"], key: "1" }, "snip"), null);
  assert.equal(validateHotkey({ modifiers: [], key: "F5" }, "snip"), null);
  assert.equal(validateHotkey({ modifiers: ["ctrl"], key: "F20" }, "snip"), null);
  assert.match(validateHotkey({ modifiers: [], key: "v" }, "snip") ?? "", /修饰键/);
  assert.match(validateHotkey({ modifiers: [], key: "F21" }, "snip") ?? "", /F1–F20/);
  assert.match(validateHotkey({ modifiers: ["meta"], key: "space" }, "snip") ?? "", /只支持/);
  assert.match(validateHotkey({ modifiers: ["meta"], key: "!" }, "snip") ?? "", /只支持/);
});

test("剪贴板键位能力以 code_for_key 为准：只支持字母/数字 + 修饰键，不支持 F 键", () => {
  assert.equal(validateHotkey({ modifiers: ["alt", "meta"], key: "V" }, "clipboard"), null);
  assert.equal(validateHotkey({ modifiers: ["ctrl", "shift"], key: "9" }, "clipboard"), null);
  assert.match(validateHotkey({ modifiers: [], key: "F5" }, "clipboard") ?? "", /不支持 F 键/);
  assert.match(validateHotkey({ modifiers: ["meta"], key: "F5" }, "clipboard") ?? "", /不支持 F 键/);
  assert.match(validateHotkey({ modifiers: [], key: "v" }, "clipboard") ?? "", /修饰键/);
  assert.match(validateHotkey({ modifiers: ["meta"], key: "space" }, "clipboard") ?? "", /只支持/);
});

test("修饰键白名单对齐后端：super 归一为 meta，fn 不参与注册", () => {
  assert.deepEqual(parseChord("super+shift+v"), { modifiers: ["shift", "meta"], key: "v" });
  assert.deepEqual(normalizeHotkey(["fn", "meta"], "v"), { modifiers: ["meta"], key: "v" });
  assert.equal(normalizeHotkey(["fn"], "v"), null);
});

test("剪贴板注册状态回显：五个状态 + 原因；未知状态不猜成功", () => {
  assert.deepEqual(hotkeyStateEcho("ok", null), { tone: "ok", code: "ok", label: "已注册", detail: "" });
  const occupied = hotkeyStateEcho("occupied", "被别的 App 占用");
  assert.equal(occupied.tone, "error");
  assert.equal(occupied.label, "被占用");
  assert.equal(occupied.detail, "被别的 App 占用");
  assert.equal(hotkeyStateEcho("occupied", null).detail, "可能被其他应用占用，未注册");
  assert.equal(hotkeyStateEcho("duplicate", null).label, "重复");
  assert.equal(hotkeyStateEcho("invalid", "键位无效").label, "无效");
  assert.equal(hotkeyStateEcho("unsupported", null).label, "不支持");
  assert.deepEqual(hotkeyStateEcho("", null), { tone: "warn", code: "unknown", label: "状态未知", detail: "尚未读取到注册结果" });
  assert.equal(hotkeyStateEcho("weird", "原因").label, "状态未知");
});

test("截图热键三态汇总：未加载/失败/回包不全不显示已注册", () => {
  const fields = ["region", "window", "fullScreen", "scroll", "ocr", "pin"];
  const okStatus = (action: string): SnipHotkeyStatus => ({
    action, label: action, chord: action, display: action, state: "ok", implemented: true,
  });
  const all = Object.fromEntries(fields.map((field) => [field, okStatus(field)]));
  assert.deepEqual(snipHotkeySummary("loading", {}, fields), { state: "loading", meta: "— · 状态读取中", broken: [] });
  assert.deepEqual(snipHotkeySummary("error", all, fields), { state: "error", meta: "— · 状态未知", broken: [] });
  const partial = Object.fromEntries(fields.slice(0, 5).map((field) => [field, okStatus(field)]));
  assert.equal(snipHotkeySummary("ready", partial, fields).state, "error");
  assert.equal(snipHotkeySummary("ready", partial, fields).meta, "— · 状态未知");
  const healthy = snipHotkeySummary("ready", all, fields);
  assert.equal(healthy.state, "ok");
  assert.equal(healthy.meta, "6 个 · 已注册");
  assert.equal(healthy.broken.length, 0);
  const broken = snipHotkeySummary("ready", { ...all, region: { ...okStatus("region"), state: "occupied", detail: "被占用" } }, fields);
  assert.equal(broken.meta, "6 个 · 1 个未生效");
  assert.equal(broken.broken[0].action, "region");
});
