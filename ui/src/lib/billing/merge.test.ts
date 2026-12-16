// 多账号合并纯函数单测（node --test）。
import { test } from "node:test";
import assert from "node:assert/strict";

import { groupInstances, mergeBalances, mergedTone, mergeWindows, toneOfInstance } from "./merge.ts";
import type { InstanceView, WindowView } from "./types.ts";

const NOW = 1_800_000_000_000;

function win(overrides: Partial<WindowView> = {}): WindowView {
  return {
    id: "claude-session",
    title: "5 小时",
    remaining: 0.8,
    used: 20,
    limit: 100,
    unit: "credits",
    resets_at_ms: NOW + 3_600_000,
    window_kind: "session",
    duration_secs: 18_000,
    cycle_id: "session@1800003600",
    badge: null,
    level: "normal",
    ...overrides,
  };
}

function instance(id: string, kind: string, windows: WindowView[] = [], overrides: Partial<InstanceView> = {}): InstanceView {
  return {
    id,
    kind,
    title: id,
    symbol: "sparkles",
    enabled: true,
    configured: true,
    visible: true,
    state: "ok",
    error_kind: null,
    error_text: null,
    last_success_ms: NOW,
    supports_usage: false,
    supports_series: false,
    range: "24h",
    supported_ranges: [],
    balance: { currency: "USD", included: null, purchased: null, windows },
    usage: null,
    ...overrides,
  };
}

test("groupInstances：同 kind 合并、异 kind 不合并、保持首次出现顺序", () => {
  const a = instance("claude", "claude", [win()]);
  const b = instance("codex", "codex", [win({ id: "codex-session" })]);
  const c = instance("claude::work", "claude", [win({ remaining: 0.4, used: 60 })]);
  const d = instance("claude::third", "claude", [win()]);
  const groups = groupInstances([a, b, c, d]);
  assert.deepEqual(groups.map((g) => g.kind), ["claude", "codex"]);
  assert.equal(groups[0].key, "group:claude");
  assert.equal(groups[0].merged, true);
  assert.deepEqual(groups[0].instances.map((i) => i.id), ["claude", "claude::work", "claude::third"]);
  assert.equal(groups[1].merged, false);
  assert.equal(groups[1].key, "group:codex");
});

test("mergeWindows：同 id 窗口按限额加权聚合已用/限额，最低剩余单独保留", () => {
  const a = instance("a", "claude", [win()]);
  const b = instance("b", "claude", [win({ remaining: 0.4, used: 60, resets_at_ms: NOW + 7_200_000 })]);
  const merged = mergeWindows([a, b], NOW);
  assert.equal(merged.length, 1);
  const w = merged[0];
  // 合计已用 80 / 限额 200 → 剩余 60%。
  assert.ok(Math.abs((w.remaining ?? 0) - 0.6) < 1e-9);
  assert.equal(w.used, 80);
  assert.equal(w.limit, 200);
  assert.equal(w.unit, "credits");
  assert.equal(w.accounts, 2);
  assert.equal(w.contributors, 2);
  assert.equal(w.worst_remaining, 0.4);
  assert.equal(w.resets_at_ms, NOW + 3_600_000);
  assert.deepEqual(w.weights, [100, 100]);
  assert.equal(w.level, "normal");
});

test("mergeWindows：无金额明细 / 跨单位时退回算术平均，不硬加金额", () => {
  const plainA = win({ used: null, limit: null, unit: null, remaining: 0.8 });
  const plainB = win({ used: null, limit: null, unit: null, remaining: 0.4 });
  let w = mergeWindows([instance("a", "x", [plainA]), instance("b", "x", [plainB])], NOW)[0];
  assert.ok(Math.abs((w.remaining ?? 0) - 0.6) < 1e-9);
  assert.equal(w.used, null);
  assert.equal(w.limit, null);
  assert.deepEqual(w.weights, [1, 1]);
  assert.equal(w.worst_remaining, 0.4);

  const credits = win({ remaining: 0.8, used: 20, limit: 100, unit: "credits" });
  const currency = win({ remaining: 0.4, used: 60, limit: 100, unit: "currency" });
  w = mergeWindows([instance("a", "x", [credits]), instance("b", "x", [currency])], NOW)[0];
  assert.ok(Math.abs((w.remaining ?? 0) - 0.6) < 1e-9, "单位不一致不能按限额加权");
  assert.equal(w.used, null);
  assert.equal(w.limit, null);
  assert.equal(w.unit, null);
});

test("mergeWindows：账号缺这个窗口 / remaining=null 不计入均值并记录贡献数", () => {
  const a = instance("a", "claude", [win({ remaining: 0.8 }), win({ id: "claude-weekly", title: "每周", remaining: 0.5, used: 50 })]);
  const b = instance("b", "claude", [win({ remaining: null, used: null, limit: null, unit: null })]);
  const merged = mergeWindows([a, b], NOW);
  const session = merged.find((w) => w.id === "claude-session")!;
  assert.equal(session.remaining, 0.8);
  assert.equal(session.contributors, 1);
  assert.equal(session.accounts, 2);
  const weekly = merged.find((w) => w.id === "claude-weekly")!;
  assert.equal(weekly.remaining, 0.5);
  assert.equal(weekly.contributors, 1);
  assert.equal(weekly.worst_remaining, 0.5);

  const onlyNull = mergeWindows([instance("c", "claude", [win({ remaining: null, used: null, limit: null, unit: null })])], NOW)[0];
  assert.equal(onlyNull.remaining, null);
  assert.equal(onlyNull.contributors, 0);
  assert.equal(onlyNull.level, "unavailable");
});

test("mergeWindows：限流角标取任意账号，level 按聚合剩余分档", () => {
  const limited = win({ remaining: 0, used: 100, limit: 100, badge: "已限流" });
  const other = win({ remaining: 0.9, used: 10, limit: 100 });
  const w = mergeWindows([instance("a", "x", [limited]), instance("b", "x", [other])], NOW)[0];
  assert.equal(w.badge, "已限流");
  assert.equal(w.worst_remaining, 0);
  assert.ok(Math.abs((w.remaining ?? 0) - 0.45) < 1e-9);
  assert.equal(w.level, "warn");
});

test("mergedTone：最严重档胜出；全部不可得才是 unavailable", () => {
  const normal = instance("n", "x", [win({ remaining: 0.8 })]);
  const danger = instance("d", "x", [win({ remaining: 0.1 })]);
  const exhausted = instance("e", "x", [win({ remaining: 0, used: 100 })]);
  assert.equal(mergedTone([normal, danger]), "danger");
  assert.equal(mergedTone([normal, exhausted]), "exhausted");
  assert.equal(mergedTone([normal, danger, exhausted]), "exhausted");
  const broken = instance("b", "x", [], { balance: null, state: "error", error_kind: "unauthorized" });
  assert.equal(mergedTone([broken]), "unavailable");
  assert.equal(mergedTone([broken, normal]), "normal");
});

test("mergeBalances：同币种余额型账号求和；混币种不给数字", () => {
  const usdA = instance("a", "deepseek", [], { balance: { currency: "USD", included: { remaining: 3, allowance: 10, period: null }, purchased: null, windows: [] } });
  const usdB = instance("b", "deepseek", [], { balance: { currency: "USD", included: null, purchased: 5, windows: [] } });
  const cny = instance("c", "deepseek", [], { balance: { currency: "CNY", included: null, purchased: 7, windows: [] } });
  const none = instance("n", "deepseek", [], { balance: { currency: "USD", included: null, purchased: null, windows: [] } });
  const sum = mergeBalances([usdA, usdB, none]);
  assert.equal(sum.currency, "USD");
  assert.equal(sum.remaining, 8);
  assert.equal(sum.contributors, 2);
  assert.equal(sum.accounts, 3);
  const mixed = mergeBalances([usdA, cny]);
  assert.equal(mixed.currency, null);
  assert.equal(mixed.remaining, null);
  assert.equal(mixed.contributors, 2);
  assert.equal(mergeBalances([none]).remaining, null);
});

test("toneOfInstance：原 cardTone 口径保持不变（正常/偏低/用尽/余额型/错误）", () => {
  assert.equal(toneOfInstance(instance("a", "x", [win({ remaining: 0.8 })])), "normal");
  assert.equal(toneOfInstance(instance("a", "x", [win({ remaining: 0.3 })])), "warn");
  assert.equal(toneOfInstance(instance("a", "x", [win({ remaining: 0.1 })])), "danger");
  assert.equal(toneOfInstance(instance("a", "x", [win({ remaining: 0 })])), "exhausted");
  assert.equal(toneOfInstance(instance("a", "x", [win({ remaining: 0.9, badge: "已限流" })])), "exhausted");
  assert.equal(toneOfInstance(instance("a", "x", [], { balance: { currency: "USD", included: null, purchased: 5, windows: [] } })), "normal");
  assert.equal(toneOfInstance(instance("a", "x", [], { balance: null, state: "error" })), "unavailable");
});
