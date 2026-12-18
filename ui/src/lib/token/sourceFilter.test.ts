/** 来源筛选纯函数单测：node --test（Node 原生 TS）。 */

import { test } from "node:test";
import assert from "node:assert/strict";

import { normalizeSourceFilter, resolveSourceFilter } from "./sourceFilter.ts";

test("normalizeSourceFilter：八个合法值原样保留，其它一律 all", () => {
  for (const id of ["all", "dsh", "claude-code", "codex", "opencode", "gemini", "copilot", "openclaw"]) {
    assert.equal(normalizeSourceFilter(id), id);
  }
  for (const bad of ["", "claude", "gpt5", "ALL", null, undefined, 42, {}]) {
    assert.equal(normalizeSourceFilter(bad), "all");
  }
});

test("resolveSourceFilter：?source= 直达优先，非法直达仍回 all 不回落设置", () => {
  assert.equal(resolveSourceFilter("opencode", "codex"), "opencode");
  assert.equal(resolveSourceFilter("bogus", "codex"), "all");
  assert.equal(resolveSourceFilter("", "codex"), "all");
});

test("resolveSourceFilter：无 ?source= 时取持久化值，非法值回 all", () => {
  assert.equal(resolveSourceFilter(null, "claude-code"), "claude-code");
  assert.equal(resolveSourceFilter(undefined, "codex"), "codex");
  assert.equal(resolveSourceFilter(null, "nope"), "all");
  assert.equal(resolveSourceFilter(null, undefined), "all");
  assert.equal(resolveSourceFilter(null, ""), "all");
});
