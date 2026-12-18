/// 定价快照展示纯函数单测：来源中文标签、时间格式化与缺失兜底（node --test）。

import { test } from "node:test";
import assert from "node:assert/strict";

import { formatPricingDay, formatPricingTime, pricingSourceLabel } from "./pricing.ts";

test("pricingSourceLabel：四种口径与缺失 / 未知兜底", () => {
  assert.equal(pricingSourceLabel("embedded"), "内嵌快照");
  assert.equal(pricingSourceLabel("cache"), "联网缓存");
  assert.equal(pricingSourceLabel("pinned"), "本机钉值");
  assert.equal(pricingSourceLabel("override"), "用户覆盖");
  assert.equal(pricingSourceLabel("other"), "—");
  assert.equal(pricingSourceLabel(null), "—");
  assert.equal(pricingSourceLabel(undefined), "—");
});

test("formatPricingTime / formatPricingDay：本地时间与缺失「—」", () => {
  // 用本地时间构造，断言与时区无关。
  const local = new Date(2026, 11, 16, 9, 5).getTime();
  assert.equal(formatPricingTime(local), "2026-12-16 09:05");
  assert.equal(formatPricingDay(local), "2026-12-16");
  assert.equal(formatPricingTime(null), "—");
  assert.equal(formatPricingTime(0), "—");
  assert.equal(formatPricingTime(Number.NaN), "—");
  assert.equal(formatPricingDay(undefined), "—");
  assert.equal(formatPricingDay(-1), "—");
});
