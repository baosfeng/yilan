import assert from "node:assert/strict";
import { test } from "node:test";
import { hotkeyHint } from "./hotkey.ts";

test("hotkey hint is null when available or unknown", () => {
  assert.equal(hotkeyHint(null), null);
  assert.equal(hotkeyHint({ hotkey_available: true, hotkey_state: "ok", hotkey_reason: null }), null);
});

test("occupied and invalid hints use different wording", () => {
  const occupied = hotkeyHint({ hotkey_available: false, hotkey_state: "occupied", hotkey_reason: "快捷键 ⌥⌘V 注册失败，可能被其他应用占用：x" });
  const invalid = hotkeyHint({ hotkey_available: false, hotkey_state: "invalid", hotkey_reason: "不支持的按键：⌥⌘X" });
  assert.ok(occupied && occupied.startsWith("全局快捷键被占用："));
  assert.ok(invalid && invalid.startsWith("全局快捷键配置无效："));
  assert.notEqual(occupied, invalid);
});
