/** M16.1：覆盖层键位 —— 仅复制 ⌘⇧C 不冲突，默认确认（Enter）不变。 */

import assert from "node:assert/strict";
import test from "node:test";

import { resolveKey } from "./keys.ts";

test("⌘⇧C 解析为 copyOnly，不占用默认确认与其它组合", () => {
  assert.deepEqual(resolveKey({ key: "c", meta: true, shift: true }), { type: "copyOnly" });
  assert.deepEqual(resolveKey({ key: "C", meta: true, shift: true }), { type: "copyOnly" });
  assert.deepEqual(resolveKey({ key: "c", meta: true, shift: false }), { type: "copyImage" });
  assert.deepEqual(resolveKey({ key: "s", meta: true, shift: false }), { type: "save" });
  assert.deepEqual(resolveKey({ key: "c", meta: false, shift: true }), { type: "tool", tool: "pick" });
  assert.deepEqual(resolveKey({ key: "Enter", meta: false, shift: false }), { type: "commit" });
  // M23 B7：⌘⇧Z 与 ⌘Y 同为重做别名；清空全部标注改 ⌘⌫。
  assert.deepEqual(resolveKey({ key: "z", meta: true, shift: true }), { type: "redo" });
  assert.deepEqual(resolveKey({ key: "y", meta: true, shift: false }), { type: "redo" });
  assert.deepEqual(resolveKey({ key: "z", meta: true, shift: false }), { type: "undo" });
  assert.deepEqual(resolveKey({ key: "Backspace", meta: true, shift: false }), { type: "clear" });
  assert.deepEqual(resolveKey({ key: "Delete", meta: true, shift: false }), { type: "clear" });
  assert.deepEqual(resolveKey({ key: "Backspace", meta: false, shift: false }), { type: "delete" });
  assert.deepEqual(resolveKey({ key: "F1", meta: false, shift: false }), { type: "toggleHints" });
  assert.deepEqual(resolveKey({ key: "a", meta: true, shift: false }), { type: "selectAll" });
  assert.deepEqual(resolveKey({ key: "f", meta: true, shift: false }), { type: "fullScreen" });
  assert.deepEqual(resolveKey({ key: "o", meta: true, shift: false }), { type: "ocr" });
  // M16.4：Tab 切控件/窗口层；Shift+Tab 保留窗口循环。
  assert.deepEqual(resolveKey({ key: "Tab", meta: false, shift: false }), { type: "layerToggle" });
  // M23 B7：⇧Tab = 上一个窗口（循环窗口）。
  assert.deepEqual(resolveKey({ key: "Tab", meta: false, shift: true }), { type: "windowCycle" });
});

test("M16.4：⌘D 复制 / ⌘] 上移 / ⌘[ 下移，裸 p / e 切气泡 / 擦除工具", () => {
  assert.deepEqual(resolveKey({ key: "d", meta: true, shift: false }), { type: "duplicate" });
  assert.deepEqual(resolveKey({ key: "D", meta: true, shift: false }), { type: "duplicate" });
  assert.deepEqual(resolveKey({ key: "]", meta: true, shift: false }), { type: "raiseZ" });
  assert.deepEqual(resolveKey({ key: "[", meta: true, shift: false }), { type: "lowerZ" });
  assert.deepEqual(resolveKey({ key: "p", meta: false, shift: false }), { type: "tool", tool: "bubble" });
  assert.deepEqual(resolveKey({ key: "e", meta: false, shift: false }), { type: "tool", tool: "eraser" });
});

test("M24 D8：⌘L 长截图 / ⌘I 贴纸 / ⌘U 上传 / ⌘⇧S 另存为；方向键微调解析", () => {
  assert.deepEqual(resolveKey({ key: "l", meta: true, shift: false }), { type: "scroll" });
  assert.deepEqual(resolveKey({ key: "L", meta: true, shift: false }), { type: "scroll" });
  assert.deepEqual(resolveKey({ key: "i", meta: true, shift: false }), { type: "sticker" });
  assert.deepEqual(resolveKey({ key: "u", meta: true, shift: false }), { type: "upload" });
  assert.deepEqual(resolveKey({ key: "s", meta: true, shift: true }), { type: "saveAs" });
  assert.deepEqual(resolveKey({ key: "S", meta: true, shift: false }), { type: "save" });
  // 裸字母仍是工具键，不被 ⌘ 组合吃掉。
  assert.deepEqual(resolveKey({ key: "l", meta: false, shift: false }), { type: "tool", tool: "line" });
  assert.deepEqual(resolveKey({ key: "i", meta: false, shift: false }), null);
  assert.deepEqual(resolveKey({ key: "u", meta: false, shift: false }), null);
  assert.deepEqual(resolveKey({ key: "s", meta: false, shift: false }), { type: "tool", tool: "spotlight" });
  assert.deepEqual(resolveKey({ key: "ArrowUp", meta: false, shift: false }), { type: "nudge", dx: 0, dy: -1, step: 1 });
  assert.deepEqual(resolveKey({ key: "ArrowRight", meta: false, shift: true }), { type: "nudge", dx: 1, dy: 0, step: 10 });
});
