import assert from "node:assert/strict";
import test from "node:test";
import { findHotkeyConflict, formatChord, formatHotkey, normalizeHotkey, parseChord, sameHotkey } from "./hotkey.ts";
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