/** 控件层命中 / 多选纯函数单测（node --test）。 */

import { test } from "node:test";
import assert from "node:assert/strict";

import {
  MAX_MULTI_REGIONS,
  addRegion,
  clampRegion,
  clampRegions,
  controlAtPoint,
  controlLabel,
  controlRoleLabel,
  escapeAction,
  removeRegionAt,
  resolveTarget,
  sameRegion,
  toggleLayer,
  toggleMultiSelection,
  toggleRegion,
} from "./targets.ts";
import type { ControlView, Rect, WindowView } from "./types.ts";

const viewport = { w: 1512, h: 982 };

function window(id: number, x: number, y: number, w: number, h: number, layer = 0): WindowView {
  return { id, x, y, w, h, owner: `App${id}`, title: "", layer, dock: layer === 20 };
}

function control(role: string, x: number, y: number, w: number, h: number, title = ""): ControlView {
  return { role, title, x, y, w, h };
}

test("toggleLayer 在 window/control 间切换；角色标签回退原值", () => {
  assert.equal(toggleLayer("window"), "control");
  assert.equal(toggleLayer("control"), "window");
  assert.equal(controlRoleLabel("AXButton"), "按钮");
  assert.equal(controlRoleLabel("AXUnknown"), "AXUnknown");
  assert.equal(controlLabel(control("AXButton", 0, 0, 10, 10, " 发送 ")), "按钮 · 发送");
  assert.equal(controlLabel(control("AXLink", 0, 0, 10, 10)), "链接");
});

test("resolveTarget：窗口层忽略控件；控件层优先控件，无效则回退窗口", () => {
  const page = window(1, 100, 100, 400, 300);
  const hit = control("AXButton", 150, 150, 80, 30, "OK");
  const point = { x: 160, y: 160 };
  const asWindow = resolveTarget([page], hit, point, viewport, "window");
  assert.equal(asWindow?.layer, "window");
  assert.deepEqual(asWindow?.rect, { x: 100, y: 100, w: 400, h: 300 });
  const asControl = resolveTarget([page], hit, point, viewport, "control");
  assert.equal(asControl?.layer, "control");
  assert.deepEqual(asControl?.rect, { x: 150, y: 150, w: 80, h: 30 });
  assert.equal(asControl?.control?.role, "AXButton");
  // 无控件（无权限 / AX 失败）→ 回退窗口。
  const fallback = resolveTarget([page], null, point, viewport, "control");
  assert.equal(fallback?.layer, "window");
  assert.deepEqual(fallback?.rect, { x: 100, y: 100, w: 400, h: 300 });
  // 控件已不含当前点（缓存过期）→ 回退窗口。
  const stale = resolveTarget([page], hit, { x: 300, y: 300 }, viewport, "control");
  assert.equal(stale?.layer, "window");
  // 控件框裁到视口内。
  const edge = resolveTarget([page], control("AXButton", 1500, 900, 100, 160), { x: 1505, y: 905 }, viewport, "control");
  assert.deepEqual(edge?.rect, { x: 1500, y: 900, w: 12, h: 82 });
  // 无窗口且无有效控件 → null。
  assert.equal(resolveTarget([], null, { x: 5, y: 5 }, viewport, "control"), null);
});

test("controlAtPoint 离开控件框即失效", () => {
  const hit = control("AXButton", 10, 10, 20, 20);
  assert.equal(controlAtPoint(hit, { x: 15, y: 15 })?.role, "AXButton");
  assert.equal(controlAtPoint(hit, { x: 40, y: 15 }), null);
  assert.equal(controlAtPoint(null, { x: 15, y: 15 }), null);
  assert.equal(controlAtPoint(hit, null), null);
});

test("多选累积/去重/切换/移除/裁剪", () => {
  const first: Rect = { x: 10, y: 20, w: 100, h: 80 };
  const second: Rect = { x: 200, y: 40, w: 150, h: 90 };
  let regions = addRegion([], first, viewport);
  assert.deepEqual(regions, [first]);
  assert.deepEqual(addRegion(regions, { x: 10.2, y: 20.1, w: 99.9, h: 80.2 }, viewport), [first]);
  regions = addRegion(regions, second, viewport);
  assert.deepEqual(regions, [first, second]);
  assert.deepEqual(toggleRegion(regions, first, viewport), [second]);
  assert.deepEqual(toggleRegion([second], second, viewport), []);
  assert.deepEqual(removeRegionAt(regions, 0), [second]);
  assert.deepEqual(removeRegionAt(regions, 99), regions);
  assert.deepEqual(addRegion([], { x: -50, y: -20, w: 100, h: 60 }, viewport), [{ x: 0, y: 0, w: 50, h: 40 }]);
  assert.deepEqual(addRegion(regions, { x: 0, y: 0, w: 0.5, h: 0.5 }, viewport), regions);
  assert.deepEqual(clampRegions([second, { x: 0, y: 0, w: 0.5, h: 0.5 }, first, second], viewport), [second, first]);
  assert.equal(sameRegion(first, { x: 10.2, y: 20.1, w: 99.9, h: 80.2 }), true);
  assert.equal(sameRegion(first, second), false);
  assert.equal(clampRegion({ x: 1400, y: 900, w: 200, h: 200 }, viewport)?.w, 112);
  assert.equal(clampRegion({ x: 2000, y: 0, w: 10, h: 10 }, viewport), null);
  assert.equal(MAX_MULTI_REGIONS, 20);
});

test("Shift+click：首个变单选，第二个进多选，已选再点移除", () => {
  const first: Rect = { x: 10, y: 20, w: 100, h: 80 };
  const second: Rect = { x: 200, y: 40, w: 150, h: 90 };
  const start = toggleMultiSelection([], null, first, viewport);
  assert.deepEqual(start, { regions: [], selection: first, added: true });
  const two = toggleMultiSelection([], start.selection, second, viewport);
  assert.deepEqual(two, { regions: [first, second], selection: null, added: true });
  // 已有单选作种子 + 再点已选区域 → 移除，剩一个回到单选。
  const removed = toggleMultiSelection(two.regions, null, first, viewport);
  assert.deepEqual(removed, { regions: [], selection: second, added: false });
  const cleared = toggleMultiSelection([], second, second, viewport);
  assert.deepEqual(cleared, { regions: [], selection: null, added: false });
});

test("Esc 优先级：选中标注 > 多选清空 > 取消", () => {
  assert.equal(escapeAction({ selectedId: 3, multiCount: 2 }), "deselect");
  assert.equal(escapeAction({ selectedId: null, multiCount: 2 }), "clearMulti");
  assert.equal(escapeAction({ selectedId: null, multiCount: 0 }), "cancel");
});
