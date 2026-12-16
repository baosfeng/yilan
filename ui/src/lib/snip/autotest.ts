/** 真机截图验收用的演示驱动（YILAN_SNIP_AUTOTEST=<scenario> 时由覆盖层自己跑）。 */

import type { Annotation, Point, Rect, ToolKind, WindowView } from "./types";
import { hitWindow } from "./windows";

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
    feather: 24,
    opacity: 0.32,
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
  windows(): WindowView[];
  /** 当前悬停命中的窗口 id（验证据此确认命中的是目标窗口）。 */
  hoverId(): number | null;
  mouseMove(point: Point): void;
  mouseDown(point: Point): void;
  mouseUp(): void;
  setTool(tool: ToolKind | null): void;
  currentColor(): string;
  copyPath(): string;
  viewport(): { w: number; h: number };
  /** 当前标注条数（M11.4 三项验收用）。 */
  count(): number;
}

/** 找命中目标窗口的点：用与覆盖层相同的命中函数验证，避开更靠前的窗口。 */
export function pointForWindow(
  windows: WindowView[],
  target: WindowView,
  viewport: { w: number; h: number },
): Point | null {
  if (target.dock) {
    const probes = [
      { x: viewport.w / 2, y: viewport.h - 2 },
      { x: viewport.w / 2, y: 2 },
      { x: 2, y: viewport.h / 2 },
    ];
    return probes.find((point) => hitWindow(windows, point, viewport)?.id === target.id) ?? null;
  }
  const fractions = [0.5, 0.2, 0.35, 0.65, 0.8, 0.1, 0.9];
  for (const fy of fractions) {
    for (const fx of fractions) {
      const point = { x: target.x + target.w * fx, y: target.y + target.h * fy };
      if (hitWindow(windows, point, viewport)?.id === target.id) return point;
    }
  }
  return null;
}

function clampPoint(point: Point, viewport: { w: number; h: number }): Point {
  return {
    x: Math.min(Math.max(point.x, 12), viewport.w - 12),
    y: Math.min(Math.max(point.y, 12), viewport.h - 12),
  };
}

async function hoverScenario(host: AutotestHost): Promise<void> {
  const all = host.windows();
  const normal = all.filter((item) => !item.dock && item.layer === 0 && item.w > 120 && item.h > 80);
  // 先静态验证哪些窗口有可命中点（避开被前窗盖住的），取两个不同窗口 + Dock。
  const targets = normal
    .map((item) => ({ window: item, point: pointForWindow(all, item, host.viewport()) }))
    .filter((item): item is { window: WindowView; point: Point } => item.point !== null)
    .slice(0, 2);
  const dock = all.find((item) => item.dock);
  const dockPoint = dock ? pointForWindow(all, dock, host.viewport()) : null;
  const plan = [
    ...targets.map((item) => ({ window: item.window, point: item.point })),
    ...(dock && dockPoint ? [{ window: dock, point: dockPoint }] : []),
  ];
  if (plan.length === 0) {
    host.setUndoBadge("没有可悬停窗口");
    return;
  }
  for (let index = 0; index < plan.length; index += 1) {
    const { window: target, point } = plan[index];
    host.mouseMove(point);
    await sleep(200);
    if (host.hoverId() !== target.id) continue;
    const name = target.dock ? "Dock 贴边带" : target.owner || target.title || "窗口";
    host.setUndoBadge(`悬停 ${index + 1}/${plan.length} · ${name}`);
    await sleep(5200);
  }
}

async function selectAllScenario(host: AutotestHost): Promise<void> {
  const center = { x: host.viewport().w / 2, y: host.viewport().h / 2 };
  host.mouseMove(center);
  await sleep(400);
  host.dispatchKey("a", { meta: true });
  host.setUndoBadge("⌘A 全选整屏");
  await sleep(6000);
  await host.commit();
  host.setUndoBadge("全屏落盘（校验像素 = 屏幕像素）");
}

async function magnifierScenario(host: AutotestHost, point: Point | null): Promise<void> {
  const target = clampPoint(point ?? { x: host.viewport().w / 2, y: host.viewport().h / 2 }, host.viewport());
  host.mouseMove(target);
  host.setUndoBadge(`放大镜 ${Math.round(target.x)}, ${Math.round(target.y)}`);
  await sleep(20000);
}

async function pickScenario(host: AutotestHost, point: Point | null): Promise<void> {
  const target = clampPoint(point ?? { x: host.viewport().w / 2, y: host.viewport().h / 2 }, host.viewport());
  host.setTool("pick");
  host.mouseMove(target);
  await sleep(800);
  host.mouseDown(target);
  host.mouseUp();
  await sleep(800);
  const picked = host.currentColor();
  host.setUndoBadge(`取色 ${picked} · ${host.copyPath()}`);
  await sleep(600);
  const view = host.viewport();
  // 固定放在左下象限（取色点在高对比色块上时，矩形颜色一眼可辨）。
  const width = Math.min(380, view.w * 0.32);
  const height = Math.min(260, view.h * 0.3);
  const rect = {
    x: Math.max(24, view.w * 0.07),
    y: Math.max(24, view.h * 0.52),
    w: width,
    h: height,
  };
  host.select(rect);
  host.setTool("rectangle");
  await sleep(600);
  const start = { x: rect.x + 40, y: rect.y + 40 };
  const end = { x: rect.x + Math.min(260, rect.w - 40), y: rect.y + Math.min(180, rect.h - 40) };
  host.mouseDown(start);
  host.mouseMove({ x: (start.x + end.x) / 2, y: (start.y + end.y) / 2 });
  host.mouseMove(end);
  host.mouseUp();
  host.setUndoBadge(`取色 ${picked} · 已设为标注默认色 · ${host.copyPath()}`);
  await sleep(20000);
}

async function demoScenario(host: AutotestHost): Promise<void> {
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
}

/**
 * M11.4 三项验收：聚光灯 → 水印 → 裁剪（拖右边框改选区）→ 撤销 / 重做 → 提交。
 * 选中的 6 条演示标注仍能正常撤销 / 重做（原 demo 场景不动）。
 */
async function m11Scenario(host: AutotestHost): Promise<void> {
  const rect = demoRect();
  host.select(rect);
  await sleep(800);
  host.clear();
  const base = host.count();

  host.setTool("spotlight");
  host.mouseDown({ x: rect.x + 120, y: rect.y + 90 });
  host.mouseMove({ x: rect.x + 300, y: rect.y + 250 });
  host.mouseUp();
  await sleep(600);
  host.setUndoBadge(`聚光灯 ${base} → ${host.count()}`);
  await sleep(1200);

  host.setTool("watermark");
  host.mouseDown({ x: rect.x + rect.w / 2, y: rect.y + rect.h / 2 });
  host.mouseUp();
  await sleep(600);
  host.setUndoBadge(`水印 → ${host.count()} 条`);
  await sleep(1200);

  // 裁剪：拖右边框，选区变窄；标注保持屏幕坐标，输出按新选区裁。
  host.setTool("crop");
  const edge = { x: rect.x + rect.w, y: rect.y + rect.h / 2 };
  host.mouseDown(edge);
  host.mouseMove({ x: edge.x - 120, y: edge.y });
  host.mouseUp();
  await sleep(600);
  host.setUndoBadge("裁剪 640 → 520");
  await sleep(1200);

  host.dispatchKey("z", { meta: true });
  await sleep(600);
  host.setUndoBadge("裁剪后撤销");
  await sleep(1200);
  host.dispatchKey("y", { meta: true });
  await sleep(600);
  host.setUndoBadge("重做裁剪");
  await sleep(1200);
  await host.commit();
}

/** 自动演示入口：按 scenario 跑悬停 / 全选 / 放大镜 / 取色 / 十标注演示。 */
export async function runAutotest(
  host: AutotestHost,
  scenario: string,
  point: Point | null,
): Promise<void> {
  try {
    await waitFor(host.ready, 6000);
    if (scenario === "hover") return await hoverScenario(host);
    if (scenario === "selectall") return await selectAllScenario(host);
    if (scenario === "magnifier") return await magnifierScenario(host, point);
    if (scenario === "pick") return await pickScenario(host, point);
    if (scenario === "m11") return await m11Scenario(host);
    return await demoScenario(host);
  } catch (error) {
    host.setUndoBadge(`ERR ${String(error)}`);
  }
}
