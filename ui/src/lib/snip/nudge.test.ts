/** M24 D8：方向键微调 —— 选区夹在屏幕内，选中标注夹在选区内；边界命中时不动。 */

import assert from "node:assert/strict";
import test from "node:test";

import { resolveKey } from "./keys.ts";
import { nudgeAnnotation, nudgeSelection } from "./nudge.ts";
import type { Annotation, Rect } from "./types.ts";

function rectAnnotation(start: Rect): Annotation {
  return {
    id: 1,
    kind: "rectangle",
    start: { x: start.x, y: start.y },
    end: { x: start.x + start.w, y: start.y + start.h },
    points: [],
    text: "",
    rotation: 0,
    z: 1,
    style: {
      color: "#ff3b30",
      lineWidth: 2,
      filled: false,
      dashed: false,
      fontSize: 14,
      bold: false,
      block: 0,
      blurRadius: 0,
      feather: 0,
      opacity: 1,
      arrowStyle: "standard",
      smooth: false,
    },
  };
}

test("方向键解析为 1px 微调，Shift 方向为 10px；带 ⌘ 的不产生微调", () => {
  assert.deepEqual(resolveKey({ key: "ArrowUp", meta: false, shift: false }), { type: "nudge", dx: 0, dy: -1, step: 1 });
  assert.deepEqual(resolveKey({ key: "ArrowRight", meta: false, shift: true }), { type: "nudge", dx: 1, dy: 0, step: 10 });
  assert.deepEqual(resolveKey({ key: "ArrowDown", meta: false, shift: false }), { type: "nudge", dx: 0, dy: 1, step: 1 });
  assert.deepEqual(resolveKey({ key: "ArrowLeft", meta: false, shift: false }), { type: "nudge", dx: -1, dy: 0, step: 1 });
  assert.equal(resolveKey({ key: "ArrowUp", meta: true, shift: false }), null);
});

test("移动选区夹在屏幕内：贴边后继续同向移动不变，反向可移动", () => {
  const viewport = { w: 100, h: 80 };
  const at = nudgeSelection({ x: 90, y: 70, w: 10, h: 10 }, 1, 1, viewport);
  assert.deepEqual(at, { x: 90, y: 70, w: 10, h: 10 });
  const moved = nudgeSelection({ x: 10, y: 10, w: 50, h: 40 }, 10, -3, viewport);
  assert.deepEqual(moved, { x: 20, y: 7, w: 50, h: 40 });
  const back = nudgeSelection({ x: 0, y: 0, w: 50, h: 40 }, -10, -10, viewport);
  assert.deepEqual(back, { x: 0, y: 0, w: 50, h: 40 });
});

test("移动选中标注夹在选区内：平移 start/end，贴边后返回 null 不改动", () => {
  const area: Rect = { x: 100, y: 100, w: 60, h: 60 };
  const annotation = rectAnnotation({ x: 110, y: 110, w: 20, h: 10 });
  const moved = nudgeAnnotation(annotation, 1, 10, area);
  assert.ok(moved);
  assert.deepEqual(moved!.start, { x: 111, y: 120 });
  assert.deepEqual(moved!.end, { x: 131, y: 130 });
  // 已贴右边界：再向右被完全夹住，无位移。
  assert.equal(nudgeAnnotation(rectAnnotation({ x: 140, y: 110, w: 20, h: 10 }), 1, 0, area), null);
  // 贴左/上边界同理。
  assert.equal(nudgeAnnotation(rectAnnotation({ x: 100, y: 100, w: 20, h: 10 }), -1, -1, area), null);
});
