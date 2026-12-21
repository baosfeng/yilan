// 用量趋势纯函数单测：时间轴 / 单调三次插值密集采样 / 断线与空态 / 悬浮时间标签（node --test，Node 26 原生 TS）。
import { test } from "node:test";
import assert from "node:assert/strict";

import { USAGE_BASELINE_Y, USAGE_CHART_HEIGHT, USAGE_CHART_WIDTH, USAGE_SPLINE_STEPS, usageAxis, usageBucketLabel, usageCurve } from "./usage.ts";
import type { UsageBucket, UsageTotals } from "./types.ts";

function totals(request_count: number): UsageTotals {
  return { request_count, usage_usd: null, input_tokens: 0, cached_input_tokens: 0, output_tokens: 0 };
}

function bucket(request_count: number | null, from_ms = 0, until_ms = 0): UsageBucket {
  return {
    from_ms,
    until_ms,
    partial: false,
    metrics: request_count == null ? null : totals(request_count),
    groups: [],
  };
}

/// 等宽小时桶序列：时间从 2025-01-01T00:00 起，每桶 1 小时。
function hourly(values: (number | null)[]): UsageBucket[] {
  const hour = 3_600_000;
  const start = new Date(2025, 0, 1, 0, 0).getTime();
  return values.map((value, index) => bucket(value, start + index * hour, start + (index + 1) * hour));
}

/// 从 path 字符串里抽出所有采样点（M/L 后跟 x y）。
function vertices(path: string): { x: number; y: number }[] {
  return [...path.matchAll(/[ML]([\d.]+) ([\d.]+)/g)].map((match) => ({ x: Number(match[1]), y: Number(match[2]) }));
}

const local = (month: number, day: number, hour: number, minute: number) => new Date(2025, month - 1, day, hour, minute).getTime();

test("usageCurve: 0 是基线有效点，null 断线不跨缺口；孤立点单独保留", () => {
  const curve = usageCurve(hourly([0, null, 10, 20]));
  assert.equal(curve.hasData, true);
  assert.equal(curve.max, 20);
  assert.equal(curve.points.length, 3);
  assert.deepEqual(curve.points.map((point) => point.index), [0, 2, 3]);
  assert.equal(curve.dots.length, 1, "被 null 隔开的 0 点没有可连线段，但仍是真实采样点");
  assert.equal(curve.dots[0].index, 0);
  assert.equal(curve.dots[0].y, USAGE_BASELINE_Y, "0 值落在基线");
  assert.equal(curve.lines.length, 1);
  assert.equal(curve.areas.length, 1);
  assert.equal(curve.last?.index, 3);
});

test("usageCurve: 相邻真实桶之间按 USAGE_SPLINE_STEPS 密集细分，点数 = 段数×细分+1", () => {
  const curve = usageCurve(hourly([0, 40, 20, 100]), USAGE_CHART_WIDTH, USAGE_CHART_HEIGHT);
  assert.equal(curve.lines.length, 1);
  const points = vertices(curve.lines[0]);
  assert.equal(points.length, 3 * USAGE_SPLINE_STEPS + 1);
  assert.equal(points[0].x, curve.points[0].x);
  assert.equal(points[points.length - 1].x, curve.points[3].x);
  assert.ok(curve.lines[0].startsWith("M"));
  assert.ok(curve.areas[0].endsWith("Z"));
  for (const point of points) {
    assert.ok(point.y >= 4 && point.y <= USAGE_BASELINE_Y, "曲线始终在绘图区内");
  }
});

test("usageCurve: 单调插值不过冲——尖锐峰值不高于真实最大值、谷底不低于 0 基线", () => {
  const curve = usageCurve(hourly([0, 100, 0, 0, 0]));
  const points = vertices(curve.lines[0]);
  const ys = points.map((point) => point.y);
  const top = Math.min(...ys);
  assert.ok(Math.abs(top - 6) < 1e-9, "峰值点 y 等于顶部内边距（6）");
  assert.ok(ys.every((y) => y <= USAGE_BASELINE_Y + 1e-9));
  assert.equal(curve.last?.value, 0);
});

test("usageCurve: 首末桶中点对齐两端轴标签，中间按真实时间差分布；时间无效时回退等距", () => {
  const hour = 3_600_000;
  const timed = usageCurve([bucket(10, 0, hour), bucket(20, hour, 2 * hour), bucket(30, 2 * hour, 3 * hour)], 360);
  assert.equal(timed.points[0].x, 3);
  assert.equal(timed.points[1].x, 3 + 0.5 * 354);
  assert.equal(timed.points[2].x, 3 + 354);
  const partial = usageCurve([bucket(10, 0, hour), bucket(20, hour, 2 * hour), bucket(30, 2 * hour, 2.5 * hour)], 360);
  assert.equal(partial.points[0].x, 3);
  assert.equal(partial.points[2].x, 3 + 354);
  assert.equal(partial.points[1].x, 3 + (1 / 1.75) * 354, "桶中点 0.5h → 1.5h → 2.25h：中间点按真实时间差 1h/1.75h 定位");
  const untimed = usageCurve([bucket(10), bucket(20), bucket(30), bucket(40)], 360);
  assert.equal(untimed.points[0].x, 3);
  assert.equal(untimed.points[1].x, 3 + (1 / 3) * 354);
  assert.equal(untimed.points[3].x, 3 + 354);
});

test("usageCurve: 全 0 / 全 null / 空数组 / 负值 / NaN → hasData=false，无路径", () => {
  const cases: UsageBucket[][] = [[], [bucket(0), bucket(0)], [bucket(null)], [bucket(-3), bucket(Number.NaN)], [bucket(0), bucket(null)]];
  for (const buckets of cases) {
    const curve = usageCurve(buckets);
    assert.equal(curve.hasData, false);
    assert.deepEqual(curve.points, []);
    assert.deepEqual(curve.lines, []);
    assert.deepEqual(curve.areas, []);
    assert.equal(curve.last, null);
  }
});

test("usageCurve: 尾部 null 不参与末点高亮；last 取最后一个有值桶", () => {
  const curve = usageCurve(hourly([5, 8, null, null]));
  assert.equal(curve.last?.index, 1);
  assert.equal(curve.lines.length, 1);
});

test("usageCurve: 两段有值区各画一条线、各自闭合面积", () => {
  const curve = usageCurve(hourly([10, 20, null, 30, 40]));
  assert.equal(curve.lines.length, 2);
  assert.equal(curve.areas.length, 2);
  assert.equal(curve.dots.length, 0);
  assert.equal(curve.points.length, 4);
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

test("usageBucketLabel: hour 给区间、跨天起点补日期；day 给 M/D", () => {
  assert.equal(usageBucketLabel({ from_ms: local(11, 15, 14, 0), until_ms: local(11, 15, 15, 0) }, "hour"), "14:00–15:00");
  assert.equal(
    usageBucketLabel({ from_ms: local(11, 15, 23, 0), until_ms: local(11, 16, 0, 0) }, "hour"),
    "11/15 23:00–00:00",
  );
  assert.equal(usageBucketLabel({ from_ms: local(11, 15, 22, 0), until_ms: local(11, 15, 22, 48) }, "hour"), "22:00–22:48");
  assert.equal(usageBucketLabel({ from_ms: local(11, 15, 0, 0), until_ms: local(11, 16, 0, 0) }, "day"), "11/15");
});
