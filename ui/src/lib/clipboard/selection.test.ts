import assert from "node:assert/strict";
import { test } from "node:test";
import { pruneSelection, selectAll, toggleSelected } from "./selection.ts";

test("toggle adds and removes ids without mutating the input", () => {
  const start = new Set<string>(["a"]);
  const added = toggleSelected(start, "b");
  assert.deepEqual([...added], ["a", "b"]);
  assert.deepEqual([...start], ["a"]);
  assert.deepEqual([...toggleSelected(added, "a")], ["b"]);
});

test("select all then prune keeps only visible ids", () => {
  const all = selectAll(["a", "b", "c"]);
  assert.deepEqual([...all], ["a", "b", "c"]);
  assert.deepEqual([...pruneSelection(all, ["b", "c", "d"])], ["b", "c"]);
  assert.equal(pruneSelection(all, []).size, 0);
});
