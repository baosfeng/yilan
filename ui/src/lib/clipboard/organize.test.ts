import assert from "node:assert/strict";
import { test } from "node:test";
import { canReorder, moveItem, normalizeTag, parseTags } from "./organize.ts";

test("normalizeTag strips hash, collapses spaces and caps at 24 chars", () => {
  assert.equal(normalizeTag("  #工作  事项 "), "工作 事项");
  assert.equal(normalizeTag("###"), "");
  assert.equal(normalizeTag("一".repeat(40)).length, 24);
});

test("parseTags splits on comma / dunhao / newline and dedupes case-insensitively", () => {
  assert.deepEqual(parseTags("Rust, rust、macos\n#Work，"), ["Rust", "macos", "Work"]);
});

test("moveItem moves forward, backward and ignores bad indexes", () => {
  const ids = ["a", "b", "c", "d"];
  assert.deepEqual(moveItem(ids, 0, 2), ["b", "c", "a", "d"]);
  assert.deepEqual(moveItem(ids, 3, 1), ["a", "d", "b", "c"]);
  assert.deepEqual(moveItem(ids, 2, 99), ["a", "b", "d", "c"]);
  assert.deepEqual(moveItem(ids, 9, 0), ids);
  assert.deepEqual(moveItem(ids, 1, 1), ids);
});

test("canReorder only when unfiltered, not searching and not selecting", () => {
  const base = { filter: "all" as const, query: "", source: null, tag: null, collection: null, selecting: false };
  assert.equal(canReorder(base), true);
  assert.equal(canReorder({ ...base, filter: "pinned" }), false);
  assert.equal(canReorder({ ...base, query: " x " }), false);
  assert.equal(canReorder({ ...base, source: "com.apple.Safari" }), false);
  assert.equal(canReorder({ ...base, tag: "work" }), false);
  assert.equal(canReorder({ ...base, collection: 1 }), false);
  assert.equal(canReorder({ ...base, selecting: true }), false);
});
