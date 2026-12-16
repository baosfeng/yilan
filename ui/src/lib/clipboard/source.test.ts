import assert from "node:assert/strict";
import { test } from "node:test";
import {
  matchesSource,
  sourceChipLabel,
  sourceFilterValue,
  sourceLabel,
  UNKNOWN_SOURCE,
} from "./source.ts";
import type { ClipSource } from "./types.ts";

const safari: ClipSource = { bundle_id: "com.apple.Safari", app_name: "Safari", count: 3 };
const nameless: ClipSource = { bundle_id: "com.example.tool", app_name: null, count: 1 };
const unknown: ClipSource = { bundle_id: null, app_name: null, count: 2 };

test("filter value falls back to the empty-source sentinel", () => {
  assert.equal(sourceFilterValue(safari), "com.apple.Safari");
  assert.equal(sourceFilterValue(unknown), UNKNOWN_SOURCE);
  assert.equal(sourceFilterValue({ ...nameless, app_name: "  " }), "com.example.tool");
});

test("labels never hide an unknown source", () => {
  assert.equal(sourceLabel(safari), "Safari");
  assert.equal(sourceLabel(nameless), "com.example.tool");
  assert.equal(sourceLabel(unknown), "—");
});

test("chip label shows the active source by name, id, or dash", () => {
  const sources = [safari, nameless, unknown];
  assert.equal(sourceChipLabel(null, sources), "来源");
  assert.equal(sourceChipLabel("com.apple.Safari", sources), "来源：Safari");
  assert.equal(sourceChipLabel("com.example.tool", sources), "来源：com.example.tool");
  assert.equal(sourceChipLabel(UNKNOWN_SOURCE, sources), "来源：—");
  // 已被清掉的来源仍显示原值，不伪装成「全部来源」
  assert.equal(sourceChipLabel("com.gone.app", sources), "来源：com.gone.app");
});

test("matchesSource combines with the empty-source sentinel", () => {
  assert.equal(matchesSource({ source_bundle_id: "com.apple.Safari" }, null), true);
  assert.equal(matchesSource({ source_bundle_id: "com.apple.Safari" }, "com.apple.Safari"), true);
  assert.equal(matchesSource({ source_bundle_id: "com.apple.Safari" }, "com.apple.Terminal"), false);
  assert.equal(matchesSource({ source_bundle_id: null }, UNKNOWN_SOURCE), true);
  assert.equal(matchesSource({ source_bundle_id: "  " }, UNKNOWN_SOURCE), true);
  assert.equal(matchesSource({ source_bundle_id: null }, "com.apple.Safari"), false);
});
