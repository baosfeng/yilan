/** 比率 / 金额 / 时长格式的纯函数单测：node --test（Node 26 原生 TS）。 */

import { test } from "node:test";
import assert from "node:assert/strict";

import {
  deltaText,
  formatBurnPerMin,
  formatCost,
  formatCostRate,
  formatDuration,
  formatMoney,
  formatRemainingCN,
  formatTokensCN,
  mainDelta,
} from "./format.ts";

test("deltaText：两边都 0 显示「—」，不假装有变化", () => {
  assert.deepEqual(deltaText(0, 0), { text: "—", tone: "none" });
  assert.deepEqual(deltaText(Number.NaN, 10), { text: "—", tone: "none" });
});

test("deltaText：上一周期 0、本周期 > 0 显示「新增」", () => {
  assert.deepEqual(deltaText(1200, 0), { text: "新增", tone: "up" });
});

test("deltaText：正常上升 / 下降给百分比", () => {
  assert.deepEqual(deltaText(900, 600), { text: "↑ 50.0%", tone: "up" });
  assert.deepEqual(deltaText(300, 600), { text: "↓ 50.0%", tone: "down" });
  assert.deepEqual(deltaText(0, 600), { text: "↓ 100.0%", tone: "down" });
});

test("deltaText：持平不显示 0.0%", () => {
  assert.deepEqual(deltaText(900, 900), { text: "持平", tone: "flat" });
});

test("deltaText：上一周期只是零头时给倍率，不再出现 725195% 这种荒谬百分比", () => {
  // 真机数据：今日 3.0M vs 昨日同期 12.4k → 24194%，改成倍率
  assert.deepEqual(deltaText(3_000_000, 12_400), { text: "↑ 242×", tone: "up" });
  // 恰好 10 倍走倍率，9.9 倍仍给百分比
  assert.deepEqual(deltaText(10_000, 1_000), { text: "↑ 10×", tone: "up" });
  assert.deepEqual(deltaText(9_900, 1_000), { text: "↑ 890.0%", tone: "up" });
});

test("formatCost：USD / CNY / 小额自适应位数 / 缺失", () => {
  assert.equal(formatCost(4.11, "USD"), "$4.11");
  assert.equal(formatCost(0.083, "USD"), "$0.083");
  assert.equal(formatCost(0.00012, "USD"), "$0.0001");
  assert.equal(formatCost(12.3, "CNY"), "¥12.30");
  assert.equal(formatCost(1.5, "CHF"), "1.50 CHF");
  assert.equal(formatCost(null, "USD"), "—");
});

test("formatCostRate / formatDuration：缺失一律「—」", () => {
  assert.equal(formatCostRate(0.24, "USD"), "$0.240/h");
  assert.equal(formatCostRate(null, "USD"), "—");
  assert.equal(formatDuration(3 * 3_600_000 + 12 * 60_000), "3h12m");
  assert.equal(formatDuration(42 * 60_000), "42m");
  assert.equal(formatDuration(0), "—");
  assert.equal(formatDuration(null), "—");
});

test("formatTokensCN：中文亿 / 万（主屏）", () => {
  assert.equal(formatTokensCN(265_000_000), "2.65 亿");
  assert.equal(formatTokensCN(331_0000), "331 万");
  assert.equal(formatTokensCN(12_345), "1 万");
  assert.equal(formatTokensCN(9_999), "9999");
  assert.equal(formatTokensCN(0), "0");
  assert.equal(formatTokensCN(null), "—");
  assert.equal(formatTokensCN(Number.NaN), "—");
});

test("formatMoney / formatBurnPerMin / formatRemainingCN：主屏口径", () => {
  assert.equal(formatMoney(4.312), "$4.31");
  assert.equal(formatMoney(0.39, "CNY"), "¥0.39");
  assert.equal(formatMoney(null), "—");
  assert.equal(formatBurnPerMin(153_000), "15.3 万/min");
  assert.equal(formatBurnPerMin(null), "—");
  assert.equal(formatRemainingCN(2 * 3600_000 + 22 * 60_000), "2 小时 22 分");
  assert.equal(formatRemainingCN(45 * 60_000), "45 分");
  assert.equal(formatRemainingCN(0), "—");
  assert.equal(formatRemainingCN(null), "—");
});

test("mainDelta：主屏「较上一周期」，上期为 0 / 缺失给「—」", () => {
  assert.deepEqual(mainDelta(0, 0), { text: "—", tone: "none" });
  assert.deepEqual(mainDelta(120, 0), { text: "—", tone: "none" });
  assert.deepEqual(mainDelta(100, 200), { text: "↓ 50.0%", tone: "down" });
  assert.deepEqual(mainDelta(300, 200), { text: "↑ 50.0%", tone: "up" });
  assert.deepEqual(mainDelta(1000, 1000), { text: "持平", tone: "none" });
});

