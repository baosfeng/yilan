import assert from "node:assert/strict";
import test from "node:test";

import { PROC_ICONS, procIconSvg, procMatches, procMeta } from "./processMeta.ts";
import { flattenTree } from "./shared.ts";

test("已知进程主显中文名与专属 logo，未知进程回退原名 + 通用图标", () => {
  const chrome = procMeta("Google Chrome");
  assert.equal(chrome.zh, "谷歌浏览器");
  assert.equal(chrome.icon, "chrome");
  assert.equal(procMeta("com.apple.WebKit.Networking").zh, "Safari 网页网络服务");
  const unknown = procMeta("/usr/local/bin/mystery");
  assert.equal(unknown.zh, "/usr/local/bin/mystery");
  assert.equal(unknown.icon, "generic");
});

test("内联 SVG 覆盖原型全部图标，未知 key 回退通用进程图标", () => {
  assert.ok(Object.keys(PROC_ICONS).length >= 18);
  assert.match(procIconSvg("chrome"), /^<svg viewBox="0 0 24 24"/);
  assert.equal(procIconSvg("nope"), procIconSvg("generic"));
});

test("搜索同时匹配中文名 / 英文名 / 别名 / PID（不区分大小写）", () => {
  assert.ok(procMatches("Google Chrome", 421, "谷歌"));
  assert.ok(procMatches("Google Chrome", 421, "chrome"));
  assert.ok(procMatches("Google Chrome", 421, "浏览器"));
  assert.ok(procMatches("Google Chrome", 421, "421"));
  assert.ok(procMatches("Safari", 2204, "safari"));
  assert.ok(procMatches("com.apple.WebKit.Networking", 700, "700"));
  assert.ok(!procMatches("Google Chrome", 421, "firefox"));
  assert.ok(procMatches("anything", null, "   "), "空查询匹配全部");
});

function node(pid: number, ppid: number, name: string, children: any[] = []): any {
  return { pid, ppid, name, cpu: 0.01, mem: 1, children };
}

const tree = [
  node(1, 0, "launchd", [
    node(420, 1, "WindowServer", [
      node(421, 420, "Google Chrome", [node(422, 421, "Google Chrome Helper (Renderer)")]),
    ]),
    node(700, 1, "com.apple.WebKit.Networking"),
  ]),
];

test("进程树搜索按中文名 / 英文名 / PID 命中并自动展开命中分支", () => {
  const byZh = flattenTree(tree, new Set(), "谷歌").map((row) => row.node.pid);
  assert.deepEqual(byZh, [1, 420, 421, 422], "父链 + 命中分支保留");
  const byEn = flattenTree(tree, new Set(), "CHROME").map((row) => row.node.pid);
  assert.ok(byEn.includes(421) && byEn.includes(422));
  const byAlias = flattenTree(tree, new Set(), "窗口").map((row) => row.node.pid);
  assert.deepEqual(byAlias, [1, 420], "别名命中节点本身，未命中子节点不展开");
  const byPid = flattenTree(tree, new Set(), "700").map((row) => row.node.pid);
  assert.deepEqual(byPid, [1, 700]);
  assert.equal(flattenTree(tree, new Set(), "no-such-process").length, 0);
  assert.deepEqual(flattenTree(tree, new Set(), "").map((row) => row.node.pid), [1], "默认只显示根，折叠子节点");
});
