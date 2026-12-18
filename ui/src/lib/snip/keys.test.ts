/** M16.1：覆盖层键位 —— 仅复制 ⌘⇧C 不冲突，默认确认（Enter）不变。 */

import assert from "node:assert/strict";
import test from "node:test";

import { resolveKey } from "./keys.ts";

test("⌘⇧C 解析为 copyOnly，不占用默认确认与其它组合", () => {
  assert.deepEqual(resolveKey({ key: "c", meta: true, shift: true }), { type: "copyOnly" });
  assert.deepEqual(resolveKey({ key: "C", meta: true, shift: true }), { type: "copyOnly" });
  assert.equal(resolveKey({ key: "c", meta: true, shift: false }), null);
  assert.deepEqual(resolveKey({ key: "c", meta: false, shift: true }), { type: "tool", tool: "pick" });
  assert.deepEqual(resolveKey({ key: "Enter", meta: false, shift: false }), { type: "commit" });
  assert.deepEqual(resolveKey({ key: "z", meta: true, shift: true }), { type: "clear" });
  assert.deepEqual(resolveKey({ key: "a", meta: true, shift: false }), { type: "selectAll" });
  assert.deepEqual(resolveKey({ key: "f", meta: true, shift: false }), { type: "fullScreen" });
  assert.deepEqual(resolveKey({ key: "o", meta: true, shift: false }), { type: "ocr" });
});
