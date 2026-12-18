import assert from "node:assert/strict";
import { test } from "node:test";
import { QuickModeState, quickConfigFromHotkey } from "./quick.ts";

const config = quickConfigFromHotkey(true, ["alt", "meta"], "v");

test("hold modifiers and repeat main key moves then confirms once", () => {
  const state = new QuickModeState();
  assert.equal(state.keydown(config, "v", ["alt", "meta"]), "activate");
  assert.equal(state.keydown(config, "V", ["alt", "meta"]), "next");
  assert.equal(state.keydown(config, "v", ["alt", "meta"]), "next");
  assert.equal(state.keyupModifier(config, "Meta"), "confirm");
  // 双粘贴防线：再松另一个修饰键 / 再按键都忽略。
  assert.equal(state.keyupModifier(config, "Alt"), "ignored");
  assert.equal(state.keydown(config, "v", ["alt", "meta"]), "ignored");
  // 重开面板 reset 后可用。
  state.reset();
  assert.equal(state.keydown(config, "v", ["alt", "meta"]), "activate");
});

test("escape cancels without latching; disabled or wrong keys are ignored", () => {
  const state = new QuickModeState();
  // 未 active 的 Esc 交给面板原有处理。
  assert.equal(state.escape(), "ignored");
  assert.equal(state.keyupModifier(config, "Meta"), "ignored");
  assert.equal(state.keydown(config, "v", ["alt"]), "ignored");
  assert.equal(state.keydown(config, "x", ["alt", "meta"]), "ignored");
  assert.equal(state.keydown(config, "v", ["alt", "meta"]), "activate");
  // 未配置的修饰键松开不确认。
  assert.equal(state.keyupModifier(config, "Shift"), "ignored");
  assert.equal(state.escape(), "cancel");
  assert.equal(state.keyupModifier(config, "Meta"), "ignored");
  assert.equal(state.keydown(quickConfigFromHotkey(false, ["alt", "meta"], "v"), "v", ["alt", "meta"]), "ignored");
});

test("hotkey modifiers are normalized (cmd/option aliases)", () => {
  const normalized = quickConfigFromHotkey(true, ["Option", "cmd", "alt"], " B ");
  assert.equal(normalized.mainKey, "b");
  assert.deepEqual(normalized.modifiers, ["alt", "meta"]);
});
