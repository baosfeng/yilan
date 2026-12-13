/** 真机截图验收用的演示数据（YILAN_SNIP_AUTOTEST=1 时由覆盖层自己驱动）。 */

import type { Annotation, Point, Rect, ToolKind } from "./types";

export function sleep(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

export async function waitFor(ready: () => boolean, timeoutMs = 3000): Promise<boolean> {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (ready()) return true;
    await sleep(100);
  }
  return ready();
}

/** 固定演示选区（点）：落在屏幕中部偏左，给工具条留位置。 */
export function demoRect(): Rect {
  return { x: 340, y: 220, w: 640, h: 440 };
}

/** 6 条演示标注：矩形 / 椭圆 / 箭头 / 高亮 / 文字 / 马赛克。 */
export function demoAnnotations(rect: Rect, nextId: () => number): Annotation[] {
  const style = {
    color: "#FF3B30",
    lineWidth: 4,
    filled: false,
    dashed: false,
    fontSize: 20,
    bold: false,
    block: 14,
    blurRadius: 14,
  };
  const make = (kind: ToolKind, start: Point, end: Point, z: number): Annotation => ({
    id: nextId(),
    kind,
    start,
    end,
    points: [],
    text: "",
    rotation: 0,
    style: { ...style },
    z,
  });
  const list: Annotation[] = [
    make("rectangle", { x: rect.x + 40, y: rect.y + 40 }, { x: rect.x + 250, y: rect.y + 170 }, 1),
    make("ellipse", { x: rect.x + 320, y: rect.y + 50 }, { x: rect.x + 490, y: rect.y + 180 }, 2),
    make("arrow", { x: rect.x + 80, y: rect.y + rect.h - 60 }, { x: rect.x + 300, y: rect.y + rect.h - 170 }, 3),
  ];
  const highlight = make(
    "highlight",
    { x: rect.x + 360, y: rect.y + rect.h - 150 },
    { x: rect.x + 560, y: rect.y + rect.h - 150 },
    4,
  );
  highlight.points = [
    { x: rect.x + 360, y: rect.y + rect.h - 150 },
    { x: rect.x + 420, y: rect.y + rect.h - 140 },
    { x: rect.x + 500, y: rect.y + rect.h - 160 },
    { x: rect.x + 560, y: rect.y + rect.h - 150 },
  ];
  highlight.style.color = "#FFD60A";
  list.push(highlight);
  const label = make(
    "text",
    { x: rect.x + 360, y: rect.y + rect.h - 90 },
    { x: rect.x + 360, y: rect.y + rect.h - 90 },
    5,
  );
  label.text = "标注示例";
  label.style.color = "#0A84FF";
  list.push(label);
  list.push(
    make(
      "mosaic",
      { x: rect.x + 60, y: rect.y + rect.h - 200 },
      { x: rect.x + 200, y: rect.y + rect.h - 90 },
      6,
    ),
  );
  return list;
}

export interface AutotestHost {
  ready(): boolean;
  select(rect: Rect): void;
  clear(): void;
  append(item: Annotation): void;
  nextId(): number;
  dispatchKey(key: string, modifiers: { meta?: boolean; shift?: boolean }): void;
  setUndoBadge(text: string): void;
  commit(): Promise<void>;
}

/** 自动演示：摆选区 → 逐条加 6 条标注（与真实拖拽同为 pushHistory 路径）→ ⌘Z → ⌘Y → 确认。 */
export async function runAutotest(host: AutotestHost): Promise<void> {
  try {
    await waitFor(host.ready, 3000);
    const rect = demoRect();
    host.select(rect);
    await sleep(1400);
    host.clear();
    for (const item of demoAnnotations(rect, host.nextId)) host.append(item);
    await sleep(2400);
    const before = demoAnnotations(rect, () => 0).length;
    host.dispatchKey("z", { meta: true });
    await sleep(1600);
    host.setUndoBadge(`${before} → ${before - 1}`);
    await sleep(1200);
    host.dispatchKey("y", { meta: true });
    await sleep(1600);
    await host.commit();
  } catch (error) {
    host.setUndoBadge(`ERR ${String(error)}`);
  }
}
