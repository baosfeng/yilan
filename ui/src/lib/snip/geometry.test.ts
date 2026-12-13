/** 选区 → 像素换算的纯函数单测：node --test（Node 26 原生 TS）。 */

import { test } from "node:test";
import assert from "node:assert/strict";

import {
  clampRect,
  composePoint,
  dragRect,
  formatSize,
  hitHandle,
  nextNumber,
  pixelSize,
  pointToPixel,
  resizeRect,
} from "./geometry.ts";

test("dragRect 反向拖拽归一、不出负宽高", () => {
  assert.deepEqual(dragRect({ x: 100, y: 80 }, { x: 20, y: 10 }), { x: 20, y: 10, w: 80, h: 70 });
  assert.deepEqual(dragRect({ x: 5, y: 5 }, { x: 5, y: 5 }), { x: 5, y: 5, w: 0, h: 0 });
});

test("clampRect 把选区夹回屏内", () => {
  assert.deepEqual(clampRect({ x: -50, y: -20, w: 100, h: 50 }, 1512, 982), {
    x: 0,
    y: 0,
    w: 100,
    h: 50,
  });
  assert.deepEqual(clampRect({ x: 1500, y: 970, w: 100, h: 50 }, 1512, 982), {
    x: 1412,
    y: 932,
    w: 100,
    h: 50,
  });
});

test("pixelSize 按 scale 换算、四舍五入、至少 1px", () => {
  assert.deepEqual(pixelSize({ x: 0, y: 0, w: 100, h: 50 }, 2), { w: 200, h: 100 });
  assert.deepEqual(pixelSize({ x: 0, y: 0, w: 100, h: 50 }, 1), { w: 100, h: 50 });
  assert.deepEqual(pixelSize({ x: 0, y: 0, w: 0.2, h: 0.2 }, 2), { w: 1, h: 1 });
  assert.deepEqual(pixelSize({ x: 0, y: 0, w: 10, h: 10 }, 0), { w: 10, h: 10 });
});

test("formatSize 输出「宽 × 高」像素文案", () => {
  assert.equal(formatSize({ x: 0, y: 0, w: 400, h: 250 }, 2), "800 × 500");
  assert.equal(formatSize({ x: 0, y: 0, w: 1512, h: 982 }, 1), "1512 × 982");
});

test("hitHandle 角优先、边缘次之、容差外为空", () => {
  const rect = { x: 100, y: 100, w: 200, h: 100 };
  assert.equal(hitHandle(rect, { x: 101, y: 101 }), "nw");
  assert.equal(hitHandle(rect, { x: 299, y: 101 }), "ne");
  assert.equal(hitHandle(rect, { x: 300, y: 199 }), "se");
  assert.equal(hitHandle(rect, { x: 101, y: 200 }), "sw");
  assert.equal(hitHandle(rect, { x: 200, y: 101 }), "n");
  assert.equal(hitHandle(rect, { x: 100, y: 150 }), "w");
  assert.equal(hitHandle(rect, { x: 200, y: 150 }), null);
  assert.equal(hitHandle(rect, { x: 400, y: 150 }), null);
});

test("resizeRect 只动被拖的边、对边固定", () => {
  const rect = { x: 100, y: 100, w: 200, h: 100 };
  assert.deepEqual(resizeRect(rect, "nw", { x: 80, y: 90 }), { x: 80, y: 90, w: 220, h: 110 });
  assert.deepEqual(resizeRect(rect, "e", { x: 400, y: 0 }), { x: 100, y: 100, w: 300, h: 100 });
  assert.deepEqual(resizeRect(rect, "s", { x: 0, y: 260 }), { x: 100, y: 100, w: 200, h: 160 });
});

test("resizeRect 不越过最小边", () => {
  const rect = { x: 100, y: 100, w: 200, h: 100 };
  assert.deepEqual(resizeRect(rect, "w", { x: 400, y: 150 }), { x: 299, y: 100, w: 1, h: 100 });
  assert.deepEqual(resizeRect(rect, "n", { x: 200, y: 400 }), { x: 100, y: 199, w: 200, h: 1 });
});

test("composePoint 先减选区原点再乘 scale", () => {
  assert.deepEqual(composePoint({ x: 120, y: 110 }, { x: 100, y: 100 }, 2), { x: 40, y: 20 });
  assert.deepEqual(pointToPixel({ x: 10, y: 10 }, 2), { x: 20, y: 20 });
  assert.deepEqual(composePoint({ x: 120, y: 110 }, { x: 100, y: 100 }, 0), { x: 20, y: 10 });
});

test("nextNumber 取已有最大值 + 1，删中间号不重排", () => {
  assert.equal(nextNumber([]), 1);
  assert.equal(nextNumber([{ kind: "number", text: "3" }]), 4);
  assert.equal(nextNumber([{ kind: "number", text: "1" }, { kind: "number", text: "5" }]), 6);
  assert.equal(nextNumber([{ kind: "rectangle", text: "9" }]), 1);
});