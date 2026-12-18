import assert from "node:assert/strict";
import test from "node:test";
import { MAGNIFY_FACTOR, magnifySourceRect } from "./magnify.ts";

test("放大镜源区域与气泡同中心、2x", () => {
  assert.equal(MAGNIFY_FACTOR, 2);
  assert.deepEqual(magnifySourceRect({ x: 100, y: 50, w: 200, h: 100 }), {
    x: 150,
    y: 75,
    w: 100,
    h: 50,
  });
  // 非正 / 非有限倍率回退 2x。
  assert.deepEqual(magnifySourceRect({ x: 0, y: 0, w: 40, h: 40 }, 0), { x: 10, y: 10, w: 20, h: 20 });
  assert.deepEqual(magnifySourceRect({ x: 0, y: 0, w: 40, h: 40 }, Number.NaN), { x: 10, y: 10, w: 20, h: 20 });
});
