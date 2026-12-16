/** 窗口命中纯函数单测：node --test（Node 26 原生 TS）。 */

import { test } from "node:test";
import assert from "node:assert/strict";

import { DOCK_BAND, cycleWindow, dockBand, hitWindow, selectionForWindow } from "./windows.ts";
import type { WindowView } from "./types.ts";

const viewport = { w: 1512, h: 982 };

function window(id: number, x: number, y: number, w: number, h: number, layer = 0): WindowView {
  return { id, x, y, w, h, owner: `App${id}`, title: "", layer, dock: layer === 20 };
}

test("dockBand 取最近一条边、带内返回整条带子", () => {
  assert.deepEqual(dockBand(viewport, { x: 700, y: 950 }), { x: 0, y: 982 - DOCK_BAND, w: 1512, h: 96 });
  assert.deepEqual(dockBand(viewport, { x: 48, y: 500 }), { x: 0, y: 0, w: 96, h: 982 });
  assert.equal(dockBand(viewport, { x: 700, y: 500 }), null);
});

test("hitWindow 按前后序取第一个命中者", () => {
  const front = window(1, 100, 100, 400, 300);
  const back = window(2, 0, 0, 1200, 800);
  assert.equal(hitWindow([front, back], { x: 200, y: 200 }, viewport)?.id, 1);
  assert.equal(hitWindow([front, back], { x: 900, y: 400 }, viewport)?.id, 2);
  assert.equal(hitWindow([front], { x: 900, y: 400 }, viewport), null);
});

test("hitWindow 整屏 Dock 只在 96pt 贴边带内命中", () => {
  const dock = window(9, 0, 0, 1512, 982, 20);
  assert.equal(hitWindow([dock], { x: 700, y: 950 }, viewport)?.id, 9);
  assert.equal(hitWindow([dock], { x: 700, y: 500 }, viewport), null);
});

test("selectionForWindow：Dock 取贴边带、普通窗口取 frame", () => {
  const dock = window(9, 0, 0, 1512, 982, 20);
  assert.deepEqual(selectionForWindow(dock, { x: 700, y: 950 }, viewport), {
    x: 0,
    y: 982 - DOCK_BAND,
    w: 1512,
    h: 96,
  });
  const page = window(1, 100, 120, 400, 300);
  assert.deepEqual(selectionForWindow(page, { x: 200, y: 200 }, viewport), {
    x: 100,
    y: 120,
    w: 400,
    h: 300,
  });
  assert.equal(selectionForWindow(null, { x: 0, y: 0 }, viewport), null);
});

test("cycleWindow 双向环绕、空表为 null", () => {
  const list = [window(1, 0, 0, 100, 100), window(2, 100, 0, 100, 100), window(3, 200, 0, 100, 100)];
  assert.equal(cycleWindow([], null), null);
  assert.equal(cycleWindow(list, null), 0);
  assert.equal(cycleWindow(list, 2), 0);
  assert.equal(cycleWindow(list, 0, -1), 2);
  assert.equal(cycleWindow(list, null, -1), 2);
});
