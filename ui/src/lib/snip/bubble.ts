/** M16.4 气泡几何纯逻辑：与 core `bubble_tail` / 渲染常量同值。 */

import type { Point, Rect } from "./types.ts";

/** 圆角半径（pt，与 core `BUBBLE_CORNER_RADIUS` 同值）。 */
export const BUBBLE_CORNER_RADIUS = 10;
/** 文字内边距（pt，与 core `BUBBLE_PADDING` 同值）。 */
export const BUBBLE_PADDING = 10;
/** 行高 = 字号 × 该比例（与 core `BUBBLE_LINE_HEIGHT` 同值）。 */
export const BUBBLE_LINE_HEIGHT = 1.25;
/** 主体填充色（固定纯白，与 core `BUBBLE_FILL` 同值）。 */
export const BUBBLE_FILL = "#FFFFFF";

/** 气泡尾巴三点：左下角两个底点 + 朝左下的尖点（与 core `bubble_tail` 同公式）。 */
export function bubbleTail(rect: Rect): [Point, Point, Point] {
  const half = Math.min(10, Math.max(4, rect.w * 0.08));
  const baseX = rect.x + rect.w * 0.22;
  const bottom = rect.y + rect.h;
  const drop = Math.min(18, Math.max(6, rect.h * 0.22));
  return [
    { x: baseX - half, y: bottom },
    { x: baseX - half * 2.2, y: bottom + drop },
    { x: baseX + half, y: bottom },
  ];
}

/**
 * 气泡文字折行：\n 硬换行，超宽逐字符换行；measure 由调用方给（Canvas 用 measureText）。
 * 与 Rust `compose::text::wrap_lines` 同策略（逐字符 wrap）。
 */
export function wrapBubbleLines(
  text: string,
  maxWidth: number,
  measure: (text: string) => number,
): string[] {
  const lines: string[] = [];
  const limit = Math.max(1, maxWidth);
  for (const paragraph of text.split("\n")) {
    let line = "";
    for (const character of [...paragraph]) {
      const next = line + character;
      if (line.length > 0 && measure(next) > limit) {
        lines.push(line);
        line = character;
      } else {
        line = next;
      }
    }
    lines.push(line);
  }
  return lines;
}
