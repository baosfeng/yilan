import assert from "node:assert/strict";
import test from "node:test";
import {
  HIT_TOLERANCE,
  annotationBounds,
  clampMoveDelta,
  deleteAnnotation,
  duplicateAnnotation,
  hitAnnotation,
  hitAnnotationHandle,
  lowerAnnotation,
  raiseAnnotation,
  resizedAnnotation,
  translateAnnotation,
  updateAnnotationStyle,
} from "./editing.ts";
import type { Annotation, Rect } from "./types.ts";

const baseStyle = {
  color: "#FF3B30",
  lineWidth: 3,
  filled: false,
  dashed: false,
  fontSize: 14,
  bold: false,
  block: 14,
  blurRadius: 14,
  feather: 24,
  opacity: 0.3,
};

function annotation(id: number, kind: Annotation["kind"], rect: Rect, z: number = id): Annotation {
  return {
    id,
    kind,
    start: { x: rect.x, y: rect.y },
    end: { x: rect.x + rect.w, y: rect.y + rect.h },
    points: [],
    text: "",
    rotation: 0,
    style: { ...baseStyle },
    z,
  };
}

test("命中按 z 降序、同 z 取数组靠后者，并带 6pt 容差", () => {
  const lower = annotation(1, "rectangle", { x: 10, y:10, w: 100, h: 100 }, 1);
  const upper = annotation(2, "ellipse", { x: 20, y: 20, w: 40, h: 40 }, 2);
  assert.equal(hitAnnotation([lower, upper], { x: 30, y: 30 })?.id, 2);
  assert.equal(hitAnnotation([lower, upper], { x: 90, y: 90 })?.id, 1);
  assert.equal(hitAnnotation([lower, upper], { x: 500, y: 500 }), null);
  // 右边界 110，容差 6：114 命中、117 不命中。
  assert.equal(HIT_TOLERANCE, 6);
  assert.equal(hitAnnotation([lower], { x: 114, y: 50 })?.id, 1);
  assert.equal(hitAnnotation([lower], { x: 117, y: 50 }), null);
  // 同 z：数组中靠后的覆盖前者。
  const a = annotation(3, "rectangle", { x: 0, y: 0, w: 50, h: 50 }, 5);
  const b = annotation(4, "rectangle", { x: 10, y: 10, w: 50, h: 50 }, 5);
  assert.equal(hitAnnotation([a, b], { x: 20, y: 20 })?.id, 4);
  assert.equal(hitAnnotation([b, a], { x: 20, y: 20 })?.id, 3);
});

test("文字 / 序号 / 水印用近似包围盒命中", () => {
  const text = annotation(1, "text", { x: 50, y: 60, w: 0, h: 0 });
  text.text = "hello";
  text.style.fontSize = 20;
  // 宽 max(20, 5×20×0.6)=60，高 24。
  assert.deepEqual(annotationBounds(text), { x: 50, y: 60, w: 60, h: 24 });
  assert.equal(hitAnnotation([text], { x: 100, y: 70 })?.id, 1);
  assert.equal(hitAnnotation([text], { x: 200, y: 70 }), null);
  const number = annotation(2, "number", { x: 100, y: 100, w: 0, h: 0 });
  number.text = "1";
  // 半径 max(11, 14×0.78)=11，再加 6 容差 → 距圆心 15 命中、18 不命中。
  assert.equal(hitAnnotation([number], { x: 115, y: 100 })?.id, 2);
  assert.equal(hitAnnotation([number], { x: 118, y: 100 }), null);
  const watermark = annotation(3, "watermark", { x: 0, y: 0, w: 0, h: 0 });
  watermark.text = "Yilan";
  watermark.anchor = "topLeft";
  const area: Rect = { x: 0, y: 0, w: 400, h: 300 };
  // 无 area 不可命中；topLeft 有 area 时在区域左上角（24pt 边距内）。
  assert.equal(hitAnnotation([watermark], { x: 5, y: 5 }), null);
  assert.equal(hitAnnotation([watermark], { x: 30, y: 30 }, area)?.id, 3);
  assert.equal(hitAnnotation([watermark], { x: 5, y: 5 }, area), null);
});

test("移动平移 start/end/points 且夹到选区内", () => {
  const stroke: Annotation = {
    ...annotation(1, "freehand", { x: 10, y: 10, w: 30, h: 20 }),
    points: [{ x: 10, y: 10 }, { x: 40, y: 30 }],
  };
  const moved = translateAnnotation(stroke, 5, -3);
  assert.deepEqual(moved.start, { x: 15, y: 7 });
  assert.deepEqual(moved.end, { x: 45, y: 27 });
  assert.deepEqual(moved.points, [{ x: 15, y: 7 }, { x: 45, y: 27 }]);
  assert.deepEqual(stroke.start, { x: 10, y: 10 });
  assert.deepEqual(stroke.points[0], { x: 10, y: 10 });
  const area: Rect = { x: 0, y: 0, w: 200, h: 200 };
  const bounds = annotationBounds(stroke, area);
  // 大幅左移 → 只能移到 x=0（-10）；大幅右移 → 右缘贴 200（位移 160）。
  assert.deepEqual(clampMoveDelta(bounds, area, -500, 0), { x: -10, y: 0 });
  assert.deepEqual(clampMoveDelta(bounds, area, 500, 0), { x: 160, y: 0 });
  assert.deepEqual(clampMoveDelta(bounds, area, 0, -500), { x: 0, y: -10 });
  assert.deepEqual(clampMoveDelta(bounds, area, 0, 500), { x: 0, y: 170 });
  // 小幅移动原样保留。
  assert.deepEqual(clampMoveDelta(bounds, area, 100, 0), { x: 100, y: 0 });
  // 包围盒比选区大 → 该轴不可移动。
  const huge = annotationBounds(annotation(2, "rectangle", { x: -10, y: -10, w: 300, h: 300 }));
  assert.deepEqual(clampMoveDelta(huge, area, 50, 50), { x: 0, y: 0 });
});

test("删除与改样式返回新数组，不原地改其它对象", () => {
  const first = annotation(1, "rectangle", { x: 0, y: 0, w: 20, h: 20 });
  const second = annotation(2, "rectangle", { x: 30, y: 30, w: 20, h: 20 });
  const list = [first, second];
  const removed = deleteAnnotation(list, 1);
  assert.deepEqual(removed.map((item) => item.id), [2]);
  assert.equal(list.length, 2);
  const styled = updateAnnotationStyle(list, 2, { color: "#0A84FF", lineWidth: 8 });
  assert.equal(styled[1].style.color, "#0A84FF");
  assert.equal(styled[1].style.lineWidth, 8);
  assert.equal(styled[0].style.color, "#FF3B30");
  assert.equal(second.style.color, "#FF3B30");
  assert.equal(styled[0], first);
});

test("拖四角缩放：区域 / 轨迹 / 气泡 / 贴纸按 bbox 映射，目标点夹到选区", () => {
  const area: Rect = { x: 0, y: 0, w: 200, h: 200 };
  const rect = annotation(1, "rectangle", { x: 10, y: 10, w: 20, h: 10 });
  const resized = resizedAnnotation(rect, "se", { x: 100, y: 80 }, area);
  assert.deepEqual(resized.start, { x: 10, y: 10 });
  assert.deepEqual(resized.end, { x: 100, y: 80 });
  assert.equal(rect.end.x, 30, "原对象不被修改");
  const clamped = resizedAnnotation(rect, "se", { x: 500, y: 500 }, area);
  assert.deepEqual(clamped.end, { x: 200, y: 200 });

  const line = annotation(2, "line", { x: 10, y: 10, w: 20, h: 10 });
  const lineResized = resizedAnnotation(line, "se", { x: 50, y: 40 }, area);
  assert.deepEqual(lineResized.end, { x: 50, y: 40 });
  assert.equal(lineResized.style.lineWidth, line.style.lineWidth);

  const stroke: Annotation = {
    ...annotation(3, "freehand", { x: 10, y: 10, w: 20, h: 20 }),
    points: [{ x: 10, y: 10 }, { x: 30, y: 30 }],
  };
  const strokeResized = resizedAnnotation(stroke, "se", { x: 60, y: 60 }, area);
  assert.deepEqual(strokeResized.points, [{ x: 10, y: 10 }, { x: 60, y: 60 }]);

  const bubble = annotation(4, "bubble", { x: 10, y: 10, w: 100, h: 50 });
  bubble.text = "hi";
  const bubbleResized = resizedAnnotation(bubble, "se", { x: 200, y: 200 }, area);
  assert.deepEqual(bubbleResized.start, { x: 10, y: 10 });
  assert.deepEqual(bubbleResized.end, { x: 200, y: 200 });
  assert.equal(bubbleResized.text, "hi");

  const sticker = annotation(5, "sticker", { x: 10, y: 10, w: 40, h: 40 });
  sticker.image = "data:image/png;base64,AAAA";
  const stickerResized = resizedAnnotation(sticker, "nw", { x: 0, y: 0 }, area);
  assert.deepEqual(stickerResized.start, { x: 0, y: 0 });
  assert.deepEqual(stickerResized.end, { x: 50, y: 50 });
  assert.equal(stickerResized.image, sticker.image);
});

test("缩放文字按高度比、序号按宽度比改字号，水印不参与", () => {
  const area: Rect = { x: 0, y: 0, w: 400, h: 400 };
  const text = annotation(1, "text", { x: 10, y: 10, w: 0, h: 0 });
  text.text = "hi";
  text.style.fontSize = 14;
  const textBounds = annotationBounds(text);
  assert.equal(textBounds.h, 14 * 1.2);
  const textResized = resizedAnnotation(
    text,
    "se",
    { x: textBounds.x + textBounds.w, y: textBounds.y + textBounds.h * 2 },
    area,
  );
  assert.equal(textResized.style.fontSize, 28);
  assert.deepEqual(textResized.start, { x: 10, y: 10 });
  assert.equal(textResized.text, "hi");

  const number = annotation(2, "number", { x: 100, y: 100, w: 0, h: 0 });
  number.text = "1";
  number.style.fontSize = 14;
  const numberBounds = annotationBounds(number);
  assert.equal(numberBounds.w, 22);
  const numberResized = resizedAnnotation(
    number,
    "se",
    { x: numberBounds.x + numberBounds.w * 2, y: numberBounds.y + numberBounds.h },
    area,
  );
  assert.equal(numberResized.style.fontSize, 28);
  assert.deepEqual(numberResized.start, { x: 111, y: 100 });

  const watermark = annotation(3, "watermark", { x: 0, y: 0, w: 0, h: 0 });
  assert.equal(resizedAnnotation(watermark, "se", { x: 100, y: 100 }, area), watermark);
});

test("四角手柄命中：只认四角、8pt 容差、水印不可缩放", () => {
  const rect = annotation(1, "rectangle", { x: 10, y: 10, w: 20, h: 10 });
  assert.equal(hitAnnotationHandle(rect, { x: 10, y: 10 }), "nw");
  assert.equal(hitAnnotationHandle(rect, { x: 30, y: 20 }), "se");
  assert.equal(hitAnnotationHandle(rect, { x: 20, y: 10 }), null, "边中点不是手柄");
  assert.equal(hitAnnotationHandle(rect, { x: 31, y: 21 }), "se");
  assert.equal(hitAnnotationHandle(rect, { x: 40, y: 20 }), null);
  const watermark = annotation(2, "watermark", { x: 0, y: 0, w: 0, h: 0 });
  assert.equal(hitAnnotationHandle(watermark, { x: 0, y: 0 }), null);
});

test("复制：新 id / z 最大 + 1 / 偏移夹在选区内；层级上下移互换 z", () => {
  const area: Rect = { x: 0, y: 0, w: 200, h: 200 };
  const first = annotation(1, "rectangle", { x: 0, y: 0, w: 20, h: 20 }, 1);
  const second = annotation(2, "rectangle", { x: 30, y: 30, w: 20, h: 20 }, 2);
  const list = [first, second];
  const copied = duplicateAnnotation(list, 1, 99, 12, 12, area);
  assert.equal(copied.length, 3);
  assert.equal(list.length, 2, "原数组不变");
  const copy = copied[2];
  assert.equal(copy.id, 99);
  assert.equal(copy.z, 3);
  assert.deepEqual(copy.start, { x: 12, y: 12 });
  assert.deepEqual(copy.end, { x: 32, y: 32 });
  assert.notEqual(copy.style, first.style);
  assert.deepEqual(duplicateAnnotation(list, 404, 100), list, "不存在的 id 原样返回");

  const edge = annotation(4, "rectangle", { x: 185, y: 190, w: 10, h: 10 }, 1);
  const edgeCopy = duplicateAnnotation([edge], 4, 98, 12, 12, area)[1];
  assert.deepEqual(edgeCopy.start, { x: 190, y: 190 }, "右下越界时只偏移到贴边");

  const raised = raiseAnnotation(list, 1);
  assert.equal(raised.find((item) => item.id === 1)?.z, 2);
  assert.equal(raised.find((item) => item.id === 2)?.z, 1);
  assert.equal(raiseAnnotation(list, 2), list, "已在最上层不变");
  assert.equal(lowerAnnotation(list, 1), list, "已在最底层不变");
  const lowered = lowerAnnotation(list, 2);
  assert.equal(lowered.find((item) => item.id === 2)?.z, 1);
  assert.equal(lowered.find((item) => item.id === 1)?.z, 2);
});

test("气泡 / 贴纸按矩形包围盒，擦除按轨迹点包围盒", () => {
  const bubble = annotation(1, "bubble", { x: 10, y: 20, w: 100, h: 50 });
  assert.deepEqual(annotationBounds(bubble), { x: 10, y: 20, w: 100, h: 50 });
  const sticker = annotation(2, "sticker", { x: 5, y: 6, w: 40, h: 30 });
  assert.deepEqual(annotationBounds(sticker), { x: 5, y: 6, w: 40, h: 30 });
  const eraser: Annotation = {
    ...annotation(3, "eraser", { x: 0, y: 0, w: 0, h: 0 }),
    start: { x: 5, y: 6 },
    end: { x: 25, y: 16 },
    points: [{ x: 5, y: 6 }, { x: 15, y: 20 }, { x: 25, y: 16 }],
  };
  assert.deepEqual(annotationBounds(eraser), { x: 5, y: 6, w: 20, h: 14 });
});
