import assert from "node:assert/strict";
import test from "node:test";

import { movePanelTab, resolvePanelTabs } from "./panelOrder.ts";

const TABS = [
  { id: "network", label: "网络" },
  { id: "clipboard", label: "剪贴板" },
  { id: "snip", label: "截图" },
  { id: "billing", label: "额度" },
  { id: "token", label: "Token" },
  { id: "system", label: "系统" },
];
const ids = (saved: readonly unknown[] | null | undefined) => resolvePanelTabs(saved, TABS).map((tab) => tab.id);

test("resolvePanelTabs: 空/缺省/全默认 → 现状默认六页原顺序", () => {
  const defaults = TABS.map((tab) => tab.id);
  assert.deepEqual(ids(undefined), defaults);
  assert.deepEqual(ids(null), defaults);
  assert.deepEqual(ids([]), defaults);
  assert.deepEqual(ids(["nope", 3, "  "]), defaults);
  assert.deepEqual(ids(defaults), defaults);
});

test("resolvePanelTabs: 设置顺序在前、去重、遗漏默认页按默认顺序追加、未知忽略", () => {
  assert.deepEqual(ids(["token", "network"]), ["token", "network", "clipboard", "snip", "billing", "system"]);
  assert.deepEqual(ids([" token ", "token", "bogus", "network"]), ["token", "network", "clipboard", "snip", "billing", "system"]);
  /// 旧默认存档（含已取消的 transfer、缺 billing）：六页一个不少，transfer 被忽略，billing 最后补上。
  assert.deepEqual(ids(["network", "system", "clipboard", "snip", "transfer", "token"]), ["network", "system", "clipboard", "snip", "token", "billing"]);
  /// 全顺序都给出时严格按设置顺序。
  assert.deepEqual(ids(["system", "token", "billing", "snip", "clipboard", "network"]), ["system", "token", "billing", "snip", "clipboard", "network"]);
});

test("movePanelTab: 上移/下移写回完整六页；首尾越界与未知 id 不变", () => {
  assert.deepEqual(movePanelTab([], TABS, "clipboard", -1), ["clipboard", "network", "snip", "billing", "token", "system"]);
  assert.deepEqual(movePanelTab([], TABS, "clipboard", 1), ["network", "snip", "clipboard", "billing", "token", "system"]);
  assert.deepEqual(movePanelTab([], TABS, "network", -1), TABS.map((tab) => tab.id));
  assert.deepEqual(movePanelTab([], TABS, "system", 1), TABS.map((tab) => tab.id));
  assert.deepEqual(movePanelTab([], TABS, "nope", 1), TABS.map((tab) => tab.id));
  /// 遗漏 id 的设置：先补全生效顺序，再移动。
  assert.deepEqual(movePanelTab(["token"], TABS, "token", 1), ["network", "token", "clipboard", "snip", "billing", "system"]);
});
