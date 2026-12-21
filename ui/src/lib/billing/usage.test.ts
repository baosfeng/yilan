// 用量图表纯函数单测：无数据桶不画柱、空态判定、坐标轴跨天标签（node --test，Node 26 原生 TS）。
import { test } from "node:test";
import assert from "node:assert/strict";

import { usageAxis, usageBars } from "./usage.ts";
import type { UsageBucket, UsageTotals } from "./types.ts";

function totals(request_count: number): UsageTotals {
  return { request_count, usage_usd: null, input_tokens: 0, cached_input_tokens: 0, output_tokens: 0 };
}

function bucket(request_count: number | null): UsageBucket {
  return {
    from_ms: 0,
    until_ms: 0,
    partial: false,
    metrics: request_count == null ? null : totals(request_count),
    groups: [],
  };
}

const local = (month: number, day: number, hour: number, minute: number) => new Date(2025, month - 1, day, hour, minute).getTime();

test("usageBars: 只画 request_count>0 的桶，0 / null / 负数不画 2px 假柱", () => {
  const { bars, hasData } = usageBars([bucket(0), bucket(null), bucket(50), bucket(100), bucket(-3)]);
  assert.equal(hasData, true);
  assert.equal(bars.length, 5);
  assert.equal(bars[0], null);
  assert.equal(bars[1], null);
  assert.equal(bars[4], null);
  const half = bars[2]!;
  const full = bars[3]!;
  // slot=20，width=max(1.2, 12.4)=12.4；高度按最大值 100 归一化（图高 46、留 4）。
  assert.equal(half.width, 12.4);
  assert.equal(half.height, 21);
  assert.equal(full.width, 12.4);
  assert.equal(full.height, 42);
  assert.equal(full.y, 4);
  assert.ok(Math.abs(full.x - 63.8) < 1e-9);
  assert.equal(full.last, false);
});

test("usageBars: 最后一个桶有数据时才标 last；极小的正数仍有最小柱高", () => {
  const { bars, hasData } = usageBars([bucket(1000), bucket(1)]);
  assert.equal(hasData, true);
  assert.equal(bars[0]!.last, false);
  assert.equal(bars[1]!.last, true);
  assert.equal(bars[1]!.height, 2);
});

test("usageBars: 全部无数据时 hasData=false（空数组 / 全 0 / 全 null）", () => {
  const cases: UsageBucket[][] = [[], [bucket(0), bucket(0)], [bucket(null)], [bucket(0), bucket(null)]];
  for (const buckets of cases) {
    const result = usageBars(buckets);
    assert.equal(result.hasData, false);
    assert.ok(result.bars.every((bar) => bar === null));
  }
});

test("usageAxis: hour 跨天时起点补 M/D HH:mm，终点保持 HH:mm", () => {
  const axis = usageAxis({ granularity: "hour", from_ms: local(11, 14, 22, 0), until_ms: local(11, 15, 22, 40) });
  assert.deepEqual(axis, { from: "11/14 22:00", to: "22:40" });
});

test("usageAxis: hour 同一天两端只给 HH:mm；跨年也补日期", () => {
  const sameDay = usageAxis({ granularity: "hour", from_ms: local(11, 15, 8, 5), until_ms: local(11, 15, 12, 30) });
  assert.deepEqual(sameDay, { from: "08:05", to: "12:30" });
  const crossYear = usageAxis({ granularity: "hour", from_ms: local(12, 31, 23, 0), until_ms: new Date(2026, 0, 1, 0, 30).getTime() });
  assert.equal(crossYear.from, "12/31 23:00");
  assert.equal(crossYear.to, "00:30");
});

test("usageAxis: day 粒度保持两端 M/D", () => {
  const axis = usageAxis({ granularity: "day", from_ms: local(11, 8, 0, 0), until_ms: local(11, 15, 0, 0) });
  assert.deepEqual(axis, { from: "11/8", to: "11/15" });
});
