// 历史曲线 Null 语义（node --test）：缺失值断线、不补 0。
import { test } from "node:test";
import assert from "node:assert/strict";

import { historySegments, historyValue, latestValue } from "./history.ts";
import type { MetricHistoryPoint } from "./api.ts";

function point(ts_ms: number, rx_bps: number | null, cpu = 0.5): MetricHistoryPoint {
  return {
    ts_ms,
    cpu,
    mem_ratio: 0.5,
    mem_used: 1_000,
    mem_total: 2_000,
    rx_bps,
    tx_bps: null,
    disk_read_bps: null,
    disk_write_bps: null,
    samples: 1,
  };
}

test("missing values break the line instead of dropping to zero", () => {
  const points = [point(1, 100), point(2, null), point(3, null), point(4, 300)];
  const segments = historySegments(points, "rx_bps", 300, 300, 88, 2);
  assert.equal(segments.length, 2);
  assert.ok(segments.every((segment) => segment.startsWith("M")));
  assert.ok(segments.every((segment) => !segment.includes("NaN")));
  // 右端点 300 是纵轴最大值，y 应为 2（顶部 pad），不是 86（底部 0 线）。
  assert.ok(segments[1].endsWith(",2.00"), segments[1]);
});

test("all-null series has no line and latest value is null", () => {
  const points = [point(1, null), point(2, null)];
  assert.deepEqual(historySegments(points, "rx_bps", 1, 300, 88, 2), []);
  assert.equal(latestValue(points, "rx_bps"), null);
  assert.equal(latestValue(points, "tx_bps"), null);
});

test("latest value skips trailing nulls and non-finite values", () => {
  const points = [point(1, 100), point(2, 250), point(3, null), point(4, Number.NaN)];
  assert.equal(latestValue(points, "rx_bps"), 250);
  assert.equal(historyValue(points[3], "rx_bps"), null);
});

test("single point yields a move segment (no division by zero)", () => {
  const segments = historySegments([point(1, 150)], "rx_bps", 300, 300, 88, 2);
  assert.equal(segments.length, 1);
  assert.ok(segments[0].startsWith("M0.00,"));
});
