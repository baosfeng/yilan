/** M23 B6：键位提示层持久化解析与当前工具徽标文案。 */

import assert from "node:assert/strict";
import test from "node:test";

import { parseKeyHintsVisible, toolKeyLabel } from "./tools.ts";

test("键位提示层缺省显示（只有显式关闭值才隐藏）", () => {
  assert.equal(parseKeyHintsVisible(null), false);
  assert.equal(parseKeyHintsVisible("1"), true);
  assert.equal(parseKeyHintsVisible("true"), true);
  assert.equal(parseKeyHintsVisible("0"), false);
  assert.equal(parseKeyHintsVisible("false"), false);
});

test("当前工具徽标：裸字母 + 中文名，无工具为移动", () => {
  assert.equal(toolKeyLabel(null), "移动");
  assert.equal(toolKeyLabel("rectangle"), "R 矩形");
  assert.equal(toolKeyLabel("pick"), "C 取色");
});
