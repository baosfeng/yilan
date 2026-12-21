/** 截图设置消费纯逻辑：标注初始样式、字族栈、马赛克块、工具栏 actions/order/hidden、滚轮调值。 */

import assert from "node:assert/strict";
import test from "node:test";

import { DEFAULT_SNIP_UI_PREFS, fontStack, prefsFromSnip, resolveToolbarTools, toolbarFromOrdered, wheelAdjustedStyle, wheelAdjustField } from "./prefs.ts";
import type { ToolKind } from "./types.ts";

const TOOLS = [
  { kind: "rectangle" },
  { kind: "arrow" },
  { kind: "text" },
  { kind: "mosaic" },
] as { kind: ToolKind }[];

test("fontStack: system/空保持默认栈，自定义族加引号并追加兜底", () => {
  const base = '-apple-system, "PingFang SC", sans-serif';
  assert.equal(fontStack("system"), base);
  assert.equal(fontStack(""), base);
  assert.equal(fontStack("Menlo"), '"Menlo", ' + base);
  assert.equal(fontStack("PingFang SC, monospace"), '"PingFang SC", monospace, ' + base);
});

test("prefsFromSnip: 标注初始样式默认值与钳制/回落", () => {
  assert.deepEqual(prefsFromSnip({}), DEFAULT_SNIP_UI_PREFS);
  assert.deepEqual(prefsFromSnip({}).annotation, {
    color: "#FF3B30",
    lineWidth: 3,
    dashed: false,
    fontSize: 14,
    bold: false,
    fontFamily: "system",
    mosaicBlock: 12,
    blurRadius: 8,
  });
  const prefs = prefsFromSnip({
    annotation: {
      color: "not-a-color",
      lineWidth: 999,
      dashed: true,
      fontSize: 2,
      bold: true,
      fontFamily: " Menlo ",
      mosaicBlock: 999,
      blurRadius: 999,
    },
    scrollAdjustEnabled: false,
    scrollMode: "manual",
    scrollMaxHeight: 100_000,
    ocrPinResult: true,
    toolbar: { showHints: false, position: "left", pinned: true, actions: ["rectangle", "rectangle", " "], order: ["text"], hidden: ["mosaic"] },
  });
  assert.equal(prefs.annotation.color, "#FF3B30");
  assert.equal(prefs.annotation.lineWidth, 20);
  assert.equal(prefs.annotation.dashed, true);
  assert.equal(prefs.annotation.fontSize, 8);
  assert.equal(prefs.annotation.bold, true);
  assert.equal(prefs.annotation.fontFamily, "Menlo");
  assert.equal(prefs.annotation.mosaicBlock, 64);
  assert.equal(prefs.annotation.blurRadius, 64);
  assert.equal(prefs.scrollAdjustEnabled, false);
  assert.equal(prefs.scrollMode, "manual");
  assert.equal(prefs.scrollMaxHeight, 100_000);
  assert.equal(prefsFromSnip({ scrollMode: "sideways" }).scrollMode, "auto");
  assert.equal(prefsFromSnip({ scrollMode: "up" }).scrollMode, "up");
  assert.equal(prefsFromSnip({ scrollMaxHeight: 1 }).scrollMaxHeight, 32_768);
  assert.equal(prefsFromSnip({ scrollMaxHeight: 999_999 }).scrollMaxHeight, 400_000);
  assert.equal(prefs.ocrPinResult, true);
  assert.deepEqual(prefs.toolbar, { showHints: false, position: "left", pinned: true, actions: ["rectangle"], order: ["text"], hidden: ["mosaic"] });
  assert.equal(prefsFromSnip({ toolbar: { position: "diagonal" } }).toolbar.position, "bottom");
  assert.equal(prefsFromSnip({ annotation: { color: "#112233FF", lineWidth: 0 } }).annotation.lineWidth, 1);
});

test("resolveToolbarTools: 默认全显示原顺序；actions 白名单、order 置前、hidden 剔除、未知忽略", () => {
  const empty = { actions: [], order: [], hidden: [] };
  assert.deepEqual(resolveToolbarTools(empty, TOOLS).map((t) => t.kind), ["rectangle", "arrow", "text", "mosaic"]);
  assert.deepEqual(resolveToolbarTools(undefined, TOOLS).map((t) => t.kind), ["rectangle", "arrow", "text", "mosaic"]);
  assert.deepEqual(
    resolveToolbarTools({ actions: ["text", "rectangle"], order: ["text", "nope"], hidden: [] }, TOOLS).map((t) => t.kind),
    ["text", "rectangle"],
  );
  assert.deepEqual(
    resolveToolbarTools({ actions: [], order: ["mosaic", "text"], hidden: ["arrow"] }, TOOLS).map((t) => t.kind),
    ["mosaic", "text", "rectangle"],
  );
  assert.deepEqual(
    resolveToolbarTools({ actions: ["text", "arrow"], order: [], hidden: ["text"] }, TOOLS).map((t) => t.kind),
    ["arrow"],
  );
});

test("toolbarFromOrdered: 显式有序列表写回 actions/order，清空 hidden", () => {
  assert.deepEqual(toolbarFromOrdered(["text", "rectangle", "text", " "]), { actions: ["text", "rectangle"], order: ["text", "rectangle"], hidden: [] });
  assert.deepEqual(toolbarFromOrdered([]), { actions: [], order: [], hidden: [] });
});

test("wheelAdjustField / wheelAdjustedStyle: 字号与线宽分路、方向、钳制", () => {
  assert.equal(wheelAdjustField(null), null);
  assert.equal(wheelAdjustField("text"), "fontSize");
  assert.equal(wheelAdjustField("number"), "fontSize");
  assert.equal(wheelAdjustField("rectangle"), "lineWidth");
  assert.equal(wheelAdjustField("watermark"), null);
  assert.equal(wheelAdjustedStyle(null, { lineWidth: 4, fontSize: 18 }, -100), null);
  assert.equal(wheelAdjustedStyle("rectangle", { lineWidth: 4, fontSize: 18 }, 0), null);
  assert.deepEqual(wheelAdjustedStyle("rectangle", { lineWidth: 4, fontSize: 18 }, -100), { lineWidth: 5, fontSize: 18 });
  assert.deepEqual(wheelAdjustedStyle("rectangle", { lineWidth: 4, fontSize: 18 }, 100), { lineWidth: 3, fontSize: 18 });
  assert.deepEqual(wheelAdjustedStyle("text", { lineWidth: 4, fontSize: 18 }, -100), { lineWidth: 4, fontSize: 19 });
  assert.equal(wheelAdjustedStyle("rectangle", { lineWidth: 20, fontSize: 18 }, -100)?.lineWidth, 20);
  assert.equal(wheelAdjustedStyle("rectangle", { lineWidth: 1, fontSize: 18 }, 100)?.lineWidth, 1);
  assert.equal(wheelAdjustedStyle("text", { lineWidth: 4, fontSize: 96 }, -100)?.fontSize, 96);
  assert.equal(wheelAdjustedStyle("text", { lineWidth: 4, fontSize: 8 }, 100)?.fontSize, 8);
});
