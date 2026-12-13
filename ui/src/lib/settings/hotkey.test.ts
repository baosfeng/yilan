import assert from "node:assert/strict";
import test from "node:test";
import { formatChord, formatHotkey, normalizeHotkey, parseChord, sameHotkey } from "./hotkey.ts";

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
