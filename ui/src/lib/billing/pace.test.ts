// 均匀消耗线 UI 纯函数单测：与 core pace.rs 用同一组边界向量（node --test，Node 26 原生 TS）。
import { test } from "node:test";
import assert from "node:assert/strict";

import { mergedPace, paceAt, paceForWindow, paceShort, paceTitle } from "./pace.ts";
import type { WindowView } from "./types.ts";

const DURATION_MS = 5 * 3_600 * 1_000;
const RESET_MS = 1_800_000_000_000;
const MID = RESET_MS - DURATION_MS / 2;

function win(overrides: Partial<WindowView> = {}): WindowView {
  return {
    id: "session",
    title: "5 小时",
    remaining: 0.5,
    used: null,
    limit: null,
    unit: null,
    resets_at_ms: RESET_MS,
    window_kind: "session",
    duration_secs: 18_000,
    cycle_id: "session@1800000000",
    badge: null,
    level: "warn",
    ...overrides,
  };
}

test("paceAt：窗口过半 → 均匀线剩 50%，消耗 75% 判超前", () => {
  const pace = paceAt(0.25, 18_000, RESET_MS, MID);
  assert.ok(pace);
  assert.ok(Math.abs(pace.expected_remaining - 0.5) < 1e-9);
  assert.ok(Math.abs(pace.deviation - 0.25) < 1e-9);
  assert.equal(pace.state, "ahead");
  assert.equal(paceShort(pace), "↑ 25pt");
  assert.match(paceTitle(pace), /消耗超前 25 个百分点/);
  assert.match(paceTitle(pace), /均匀线应剩 50\.0%/);
});

test("paceAt：落后 / 持平 / 容差内外", () => {
  const behind = paceAt(0.75, 18_000, RESET_MS, MID);
  assert.equal(behind?.state, "behind");
  assert.equal(paceShort(behind), "↓ 25pt");
  assert.match(paceTitle(behind), /消耗落后 25 个百分点/);
  assert.equal(paceAt(0.5, 18_000, RESET_MS, MID)?.state, "on_pace");
  assert.equal(paceShort(paceAt(0.5, 18_000, RESET_MS, MID)), "持平");
  assert.equal(paceAt(0.495, 18_000, RESET_MS, MID)?.state, "on_pace");
  assert.equal(paceAt(0.48, 18_000, RESET_MS, MID)?.state, "ahead");
  assert.equal(paceAt(0.52, 18_000, RESET_MS, MID)?.state, "behind");
});

test("paceAt：窗口刚开始期望线 = 100%，开始之前也钳在 100%", () => {
  const start = RESET_MS - DURATION_MS;
  const fresh = paceAt(1.0, 18_000, RESET_MS, start);
  assert.equal(fresh?.expected_remaining, 1);
  assert.equal(fresh?.state, "on_pace");
  assert.equal(paceAt(0.9, 18_000, RESET_MS, start)?.state, "ahead");
  assert.equal(paceAt(1.0, 18_000, RESET_MS, start - 60_000)?.expected_remaining, 1);
});

test("paceAt：窗口结束 / 结束之后期望线 = 0%，没用完判落后", () => {
  const atReset = paceAt(0.3, 18_000, RESET_MS, RESET_MS);
  assert.equal(atReset?.expected_remaining, 0);
  assert.equal(atReset?.state, "behind");
  const after = paceAt(0, 18_000, RESET_MS, RESET_MS + 60_000);
  assert.equal(after?.expected_remaining, 0);
  assert.equal(after?.state, "on_pace");
});

test("paceAt：无重置时间 / 无时长 / 无剩余 → null（不伪造对照线）", () => {
  assert.equal(paceAt(0.5, 18_000, null, MID), null);
  assert.equal(paceAt(0.5, 18_000, undefined, MID), null);
  assert.equal(paceAt(0.5, 0, RESET_MS, MID), null);
  assert.equal(paceAt(0.5, -1, RESET_MS, MID), null);
  assert.equal(paceAt(null, 18_000, RESET_MS, MID), null);
  assert.equal(paceForWindow(win({ resets_at_ms: null }), MID), null);
  assert.equal(paceForWindow(win({ duration_secs: null }), MID), null);
});

test("paceAt：剩余 > 100% / < 0 / NaN → null，不静默钳制", () => {
  assert.equal(paceAt(1.01, 18_000, RESET_MS, MID), null);
  assert.equal(paceAt(-0.01, 18_000, RESET_MS, MID), null);
  assert.equal(paceAt(Number.NaN, 18_000, RESET_MS, MID), null);
  assert.equal(paceAt(Number.POSITIVE_INFINITY, 18_000, RESET_MS, MID), null);
  assert.ok(paceAt(0, 18_000, RESET_MS, MID));
  assert.ok(paceAt(1, 18_000, RESET_MS, MID));
});

test("mergedPace：多账号均匀线按同一权重加权，再与合并剩余比较", () => {
  const a = win({ id: "session", remaining: 0.8, limit: 100, used: 20, unit: "credits" });
  const b = win({ id: "session", remaining: 0.4, limit: 100, used: 60, unit: "credits" });
  const pace = mergedPace([a, b], [100, 100], 0.6, MID);
  assert.ok(pace);
  assert.ok(Math.abs(pace.expected_remaining - 0.5) < 1e-9);
  assert.equal(pace.state, "behind");
  // 权重 1:3 → 期望线 = (0.5*1 + 0.5*3)/4 = 0.5；剩余 0.5 时持平。
  assert.equal(mergedPace([a, b], [1, 3], 0.5, MID)?.state, "on_pace");
  // 没有可算的窗口 → null。
  assert.equal(mergedPace([win({ resets_at_ms: null })], [1], 0.5, MID), null);
  assert.equal(mergedPace([a, b], [1, 1], null, MID), null);
});
