import assert from "node:assert/strict";
import { test } from "node:test";
import { previewSegments } from "./preview.ts";

const text = (segments: { text: string }[]) => segments.map((segment) => segment.text).join("");

test("highlights split preview by unicode scalar ranges", () => {
  const ascii = previewSegments("foo bar Foo", [[0, 3], [8, 11]]);
  assert.deepEqual(ascii, [
    { text: "foo", mark: true },
    { text: " bar ", mark: false },
    { text: "Foo", mark: true },
  ]);
  // emoji 占 1 个标量：😀 在 "剪贴😀board" 中下标 2，board 是 [3, 8)。
  const emoji = previewSegments("剪贴😀board", [[3, 8]]);
  assert.deepEqual(emoji, [
    { text: "剪贴😀", mark: false },
    { text: "board", mark: true },
  ]);
  // 无范围 = 单段未标记（旧渲染路径）。
  assert.deepEqual(previewSegments("plain"), [{ text: "plain", mark: false }]);
  // 越界范围夹紧，不产生负下标。
  assert.deepEqual(previewSegments("ab", [[-5, 99]]), [{ text: "ab", mark: true }]);
});

test("special symbols show newline/tab/edge spaces only when enabled", () => {
  const raw = "  hi\n\tthere  ";
  assert.equal(text(previewSegments(raw, [], false)), raw);
  assert.equal(text(previewSegments(raw, [], true)), "␣␣hi↵⇥there␣␣");
  // 中间空格保持原样；空串为空。
  assert.equal(text(previewSegments("a b", [], true)), "a b");
  assert.deepEqual(previewSegments("", [], true), []);
  // 高亮 + 符号不串位：换行符换成 ↵ 后 mark 仍落在原来的下标范围。
  const marked = previewSegments("a\nb", [[2, 3]], true);
  assert.deepEqual(marked, [
    { text: "a↵", mark: false },
    { text: "b", mark: true },
  ]);
});
