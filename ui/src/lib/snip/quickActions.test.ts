/** M16.4：提交后快速动作条 —— 显示条件与按钮集合。 */

import assert from "node:assert/strict";
import test from "node:test";

import { quickActionButtons, quickActionEntries, quickActionForDigit, quickActionTarget } from "./quickActions.ts";

const cfg = { showQuickActions: false, openWith: "" };

test("默认确认自动关闭：quickActions=false 不显示动作条", () => {
  assert.equal(
    quickActionTarget({ path: "/tmp/a.png", saved: true, quickActions: false }, cfg),
    null,
  );
  assert.equal(
    quickActionTarget({ path: "/tmp/a.png", saved: true }, cfg),
    null,
    "旧后端缺省 quickActions + 本地未开启 → 不显示",
  );
});

test("quickActions=true 且有落盘路径才显示", () => {
  assert.deepEqual(
    quickActionTarget(
      { path: " /tmp/a.png ", saved: true, quickActions: true },
      { showQuickActions: true, openWith: " Preview " },
    ),
    { path: "/tmp/a.png", openWith: "Preview" },
  );
  assert.equal(
    quickActionTarget({ path: "", saved: false, quickActions: true }, cfg),
    null,
    "仅复制未落盘没有路径 → 不显示",
  );
  assert.equal(
    quickActionTarget({ path: "/tmp/a.png", saved: false, quickActions: true }, cfg),
    null,
    "无落盘路径不显示",
  );
});

test("旧后端兜底：本地 showQuickActions + saved 才显示", () => {
  assert.deepEqual(
    quickActionTarget(
      { path: "/tmp/a.png", saved: true },
      { showQuickActions: true, openWith: "" },
    ),
    { path: "/tmp/a.png", openWith: "" },
  );
  assert.equal(
    quickActionTarget(
      { path: "/tmp/a.png", saved: false },
      { showQuickActions: true, openWith: "" },
    ),
    null,
  );
});

test("配置了 App 才出现「用配置 App 打开」", () => {
  assert.deepEqual(
    quickActionButtons("  ").map((item) => item.kind),
    ["open", "reveal", "copyPath"],
  );
  assert.deepEqual(
    quickActionButtons("Preview").map((item) => item.kind),
    ["open", "reveal", "copyPath", "openWith"],
  );
  assert.deepEqual(
    quickActionButtons("Preview").map((item) => item.label),
    ["打开文件", "在 Finder 显示", "复制路径", "用配置 App 打开"],
  );
});

test("M23 B9：动作按 1–9 编号，数字键触发对应动作，越界返回 null", () => {
  const entries = quickActionEntries("Preview");
  assert.deepEqual(
    entries.map((item) => [item.index, item.kind, item.label]),
    [
      [1, "open", "打开文件"],
      [2, "reveal", "在 Finder 显示"],
      [3, "copyPath", "复制路径"],
      [4, "openWith", "用配置 App 打开"],
      [5, "close", "关闭"],
    ],
  );
  assert.equal(quickActionForDigit("Preview", 1)?.kind, "open");
  assert.equal(quickActionForDigit("", 4)?.kind, "close");
  assert.equal(quickActionForDigit("Preview", 5)?.kind, "close");
  assert.equal(quickActionForDigit("", 5), null);
  assert.equal(quickActionForDigit("", 9), null);
  assert.equal(quickActionForDigit("", 0), null);
});
