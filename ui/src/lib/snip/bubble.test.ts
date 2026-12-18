import assert from "node:assert/strict";
import test from "node:test";
import {
  BUBBLE_CORNER_RADIUS,
  BUBBLE_FILL,
  BUBBLE_LINE_HEIGHT,
  BUBBLE_PADDING,
  bubbleTail,
  wrapBubbleLines,
} from "./bubble.ts";

function close(actual: number, expected: number): void {
  assert.ok(Math.abs(actual - expected) < 1e-9, `${actual} != ${expected}`);
}

test("气泡常量与 core 同值", () => {
  assert.equal(BUBBLE_CORNER_RADIUS, 10);
  assert.equal(BUBBLE_PADDING, 10);
  assert.equal(BUBBLE_LINE_HEIGHT, 1.25);
  assert.equal(BUBBLE_FILL, "#FFFFFF");
});

test("气泡尾巴与 core bubble_tail 同公式（含上下限夹取）", () => {
  const normal = bubbleTail({ x: 10, y: 20, w: 100, h: 40 });
  close(normal[0].x, 24);
  close(normal[0].y, 60);
  close(normal[1].x, 14.4);
  close(normal[1].y, 68.8);
  close(normal[2].x, 40);
  close(normal[2].y, 60);

  const large = bubbleTail({ x: 0, y: 0, w: 200, h: 100 });
  assert.deepEqual(large, [{ x: 34, y: 100 }, { x: 22, y: 118 }, { x: 54, y: 100 }]);

  const small = bubbleTail({ x: 0, y: 0, w: 20, h: 20 });
  close(small[0].x, 0.4);
  close(small[1].x, -4.4);
  close(small[1].y, 26);
  close(small[2].x, 8.4);
});

test("气泡文字逐字符折行、\\n 硬换行、超宽单字独立成行", () => {
  const measure = (text: string): number => [...text].length * 10;
  assert.deepEqual(wrapBubbleLines("abcdef", 30, measure), ["abc", "def"]);
  assert.deepEqual(wrapBubbleLines("ab\ncd", 100, measure), ["ab", "cd"]);
  assert.deepEqual(wrapBubbleLines("你好呀", 20, measure), ["你好", "呀"]);
  assert.deepEqual(wrapBubbleLines("", 100, measure), [""]);
  // 单个字符超过宽度也不丢字（仍独立成行）。
  assert.deepEqual(wrapBubbleLines("ABCD", 5, measure), ["A", "B", "C", "D"]);
});
