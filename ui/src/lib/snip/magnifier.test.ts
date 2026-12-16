/** 放大镜纯函数单测：node --test（Node 26 原生 TS）。 */

import { test } from "node:test";
import assert from "node:assert/strict";

import {
  MAGNIFIER_GAP,
  MAGNIFIER_READOUT_HEIGHT,
  MAGNIFIER_SIZE,
  MAGNIFIER_SPAN,
  MAGNIFIER_ZOOM,
  formatHex,
  formatRgb,
  planMagnifier,
  toPixelPoint,
} from "./magnifier.ts";

const viewport = { w: 1512, h: 982 };

test("planMagnifier 居中采样、方块放光标右下", () => {
  const plan = planMagnifier({ x: 400, y: 300 }, viewport);
  assert.equal(MAGNIFIER_SPAN, 15);
  assert.deepEqual(plan.source, { x: 392.5, y: 292.5, w: 15, h: 15 });
  assert.deepEqual(plan.dest, { x: 418, y: 318, w: 120, h: 120 });
  assert.deepEqual(plan.crosshair, { x: 60, y: 60 });
  assert.equal(plan.readoutAbove, false);
  assert.equal(plan.readout.y, plan.dest.y + MAGNIFIER_SIZE + 4);
});

test("planMagnifier 右边放不下翻到左侧", () => {
  const plan = planMagnifier({ x: 1500, y: 400 }, viewport);
  assert.equal(plan.dest.x, 1500 - MAGNIFIER_GAP - MAGNIFIER_SIZE);
  assert.equal(plan.source.x, 1492.5);
  assert.equal(plan.crosshair.x, (1500 - plan.source.x) * MAGNIFIER_ZOOM);
});

test("planMagnifier 贴底时文案翻到方块上方", () => {
  const plan = planMagnifier({ x: 700, y: 970 }, viewport);
  assert.equal(plan.readoutAbove, true);
  assert.equal(plan.dest.y + MAGNIFIER_SIZE, 970 - MAGNIFIER_GAP);
  assert.equal(plan.readout.y + MAGNIFIER_READOUT_HEIGHT, plan.dest.y - 4);
});

test("planMagnifier 贴边时采样区夹回屏内、十字跟随", () => {
  const plan = planMagnifier({ x: 2, y: 2 }, viewport);
  assert.equal(plan.source.x, 0);
  assert.equal(plan.source.y, 0);
  assert.equal(plan.crosshair.x, 16);
  assert.equal(plan.crosshair.y, 16);
});

test("toPixelPoint 按 scale 换算（含非法 scale 兜底）", () => {
  assert.deepEqual(toPixelPoint({ x: 10, y: 20 }, 2), { x: 20, y: 40 });
  assert.deepEqual(toPixelPoint({ x: 10, y: 20 }, 0), { x: 10, y: 20 });
});

test("颜色格式化：hex 固定六位大写、rgb 十进制", () => {
  assert.equal(formatHex(18, 179, 76), "#12B34C");
  assert.equal(formatRgb(18, 179, 76), "rgb(18, 179, 76)");
  assert.equal(formatHex(0, 0, 0), "#000000");
  assert.equal(formatHex(300, -2, 12), "#FF000C");
});
