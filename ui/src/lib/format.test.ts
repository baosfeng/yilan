import assert from "node:assert/strict";
import test from "node:test";

import { formatBytes, formatBytesShort, formatRate, getNumberUnitStyle, setNumberUnitStyle } from "./format.ts";

test("numberUnitStyle=automatic 保持现状口径：容量短单位、速率完整单位", () => {
  assert.equal(getNumberUnitStyle(), "automatic");
  assert.equal(formatBytesShort(1500), "1.50 K");
  assert.equal(formatBytesShort(9_290_000), "9.29 M");
  assert.equal(formatBytesShort(512), "512 B");
  assert.equal(formatRate(512), "512 B/s");
  assert.equal(formatRate(12_500), "12.5 KB/s");
  assert.equal(formatRate(9_290_000), "9.29 MB/s");
  assert.equal(formatBytes(9_290_000, "automatic"), "9.29 M");
  assert.equal(formatRate(9_290_000, "automatic"), "9.29 MB/s");
});

test("short 全部紧凑（K/M、K/s）；full 全部完整（KB/MB、KB/s）", () => {
  assert.equal(formatBytes(9_290_000, "short"), "9.29 M");
  assert.equal(formatBytes(9_290_000, "full"), "9.29 MB");
  assert.equal(formatBytes(1_500_000, "full"), "1.50 MB");
  assert.equal(formatBytes(512, "full"), "512 B");
  assert.equal(formatRate(9_290_000, "short"), "9.29 M/s");
  assert.equal(formatRate(12_500, "short"), "12.5 K/s");
  assert.equal(formatRate(512, "short"), "512 B/s");
  assert.equal(formatRate(9_290_000, "full"), "9.29 MB/s");
  assert.equal(formatRate(512, "full"), "512 B/s");
});

test("setNumberUnitStyle 驱动全局入口；非法值回落 automatic；显式 style 优先", () => {
  try {
    setNumberUnitStyle("full");
    assert.equal(getNumberUnitStyle(), "full");
    assert.equal(formatBytesShort(9_290_000), "9.29 MB");
    assert.equal(formatRate(9_290_000), "9.29 MB/s");
    setNumberUnitStyle("short");
    assert.equal(formatBytesShort(9_290_000), "9.29 M");
    assert.equal(formatRate(9_290_000), "9.29 M/s");
    setNumberUnitStyle("bogus");
    assert.equal(getNumberUnitStyle(), "automatic");
    assert.equal(formatBytesShort(9_290_000), "9.29 M");
    assert.equal(formatRate(9_290_000), "9.29 MB/s");
    setNumberUnitStyle("full");
    assert.equal(formatBytes(9_290_000, "short"), "9.29 M");
    assert.equal(formatRate(9_290_000, "short"), "9.29 M/s");
  } finally {
    setNumberUnitStyle("automatic");
  }
});
