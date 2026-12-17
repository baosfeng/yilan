import assert from "node:assert/strict";
import test from "node:test";

import {
  WHEEL_LINE_PX,
  clampScrollTop,
  easeOutCubic,
  normalizeWheelDelta,
  smoothScrollFrame,
  wheelScrollDelta,
} from "./scrollSmoothing.ts";
import type { SmoothingConfig, WheelScrollContext } from "./scrollSmoothing.ts";

const ON: SmoothingConfig = { enabled: true, speedGain: 1, duration: 300, minStep: 0.5, reverse: false };
const BASE: WheelScrollContext = { deltaX: 0, deltaY: 100, deltaMode: 0, scrollTop: 200, scrollHeight: 2000, clientHeight: 500 };
const ctx = (patch: Partial<WheelScrollContext> = {}): WheelScrollContext => ({ ...BASE, ...patch });
const cfg = (patch: Partial<SmoothingConfig> = {}): SmoothingConfig => ({ ...ON, ...patch });

test("wheelScrollDelta: 关闭时不接管（默认 enabled=false 行为不变）", () => {
  assert.equal(wheelScrollDelta(ctx(), cfg({ enabled: false })), null);
  assert.equal(wheelScrollDelta(ctx(), { ...ON, enabled: false }), null);
});

test("wheelScrollDelta: speedGain 放大、minStep 兜底、reverse 反向", () => {
  assert.equal(wheelScrollDelta(ctx({ deltaY: 100 }), cfg({ speedGain: 2 })), 200);
  assert.equal(wheelScrollDelta(ctx({ deltaY: 0.1 }), cfg({ speedGain: 1, minStep: 2 })), 2);
  assert.equal(wheelScrollDelta(ctx({ deltaY: -0.1 }), cfg({ minStep: 2 })), -2);
  assert.equal(wheelScrollDelta(ctx({ deltaY: 100 }), cfg({ reverse: true })), -100);
  /// 夹紧非法配置：gain/minStep 越界回落。
  assert.equal(wheelScrollDelta(ctx({ deltaY: 100 }), cfg({ speedGain: 99 })), 1000);
  assert.equal(wheelScrollDelta(ctx({ deltaY: 0.01 }), cfg({ speedGain: 1, minStep: -5 })), 0.01);
  assert.equal(wheelScrollDelta(ctx({ deltaY: 0.01 }), cfg({ speedGain: 1, minStep: Number.NaN })), 0.5);
});

test("wheelScrollDelta: 横向 / 捏合 / 不可滚 / 边界向外回落原生", () => {
  assert.equal(wheelScrollDelta(ctx({ deltaX: 30, deltaY: 5 }), cfg()), null);
  assert.equal(wheelScrollDelta(ctx({ ctrlKey: true }), cfg()), null);
  assert.equal(wheelScrollDelta(ctx({ deltaY: 0 }), cfg()), null);
  assert.equal(wheelScrollDelta(ctx({ scrollHeight: 500 }), cfg()), null);
  assert.equal(wheelScrollDelta(ctx({ scrollTop: 0, deltaY: -10 }), cfg()), null);
  assert.equal(wheelScrollDelta(ctx({ scrollTop: 1500, deltaY: 10 }), cfg()), null);
  assert.equal(wheelScrollDelta(ctx({ scrollTop: 1499, deltaY: 10 }), cfg()), 10);
  /// reverse 后方向也参与边界判断。
  assert.equal(wheelScrollDelta(ctx({ scrollTop: 0, deltaY: 10 }), cfg({ reverse: true })), null);
});

test("normalizeWheelDelta: line/page 换算", () => {
  assert.equal(normalizeWheelDelta(3, 1, 500), 3 * WHEEL_LINE_PX);
  assert.equal(normalizeWheelDelta(2, 2, 500), 1000);
  assert.equal(normalizeWheelDelta(1, 2, 0), 1);
  assert.equal(normalizeWheelDelta(12.5, 0, 500), 12.5);
  assert.equal(normalizeWheelDelta(Number.NaN, 0, 500), 0);
});

test("easeOutCubic / smoothScrollFrame: 起点终点、单调、边界", () => {
  assert.equal(easeOutCubic(0), 0);
  assert.equal(easeOutCubic(1), 1);
  assert.equal(easeOutCubic(-1), 0);
  assert.equal(easeOutCubic(2), 1);
  assert.ok(easeOutCubic(0.5) > 0.5, "ease-out 前半段应快于线性");
  assert.deepEqual(smoothScrollFrame({ from: 100, to: 300, elapsed: 0, duration: 300 }), { top: 100, done: false });
  const early = smoothScrollFrame({ from: 100, to: 300, elapsed: 100, duration: 300 });
  const mid = smoothScrollFrame({ from: 100, to: 300, elapsed: 200, duration: 300 });
  assert.ok(early.top > 100 && early.top < mid.top && mid.top < 300);
  assert.equal(early.done, false);
  assert.deepEqual(smoothScrollFrame({ from: 100, to: 300, elapsed: 300, duration: 300 }), { top: 300, done: true });
  assert.deepEqual(smoothScrollFrame({ from: 100, to: 300, elapsed: 999, duration: 300 }), { top: 300, done: true });
  /// duration=0：立即到位，不发动画。
  assert.deepEqual(smoothScrollFrame({ from: 100, to: 300, elapsed: 0, duration: 0 }), { top: 300, done: true });
  /// 反向滚动（目标小于起点）同样成立。
  assert.equal(smoothScrollFrame({ from: 300, to: 100, elapsed: 150, duration: 300 }).top < 300, true);
});

test("clampScrollTop: 0..maxScroll 且非法值归零", () => {
  assert.equal(clampScrollTop(-10, 2000, 500), 0);
  assert.equal(clampScrollTop(9999, 2000, 500), 1500);
  assert.equal(clampScrollTop(120, 2000, 500), 120);
  assert.equal(clampScrollTop(Number.NaN, 2000, 500), 0);
  assert.equal(clampScrollTop(10, 300, 500), 0);
});
