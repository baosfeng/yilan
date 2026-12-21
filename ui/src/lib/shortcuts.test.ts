import assert from "node:assert/strict";
import test from "node:test";
import { defaultSettings } from "./settings/defaults.ts";
import { buildShortcutGroups } from "./shortcuts.ts";

function source() {
  const settings = defaultSettings();
  return { clipboard: settings.clipboard, snip: settings.snip };
}

test("速查固定四组：全局 / 剪贴板 / 截图 / 设置，且每组非空", () => {
  const groups = buildShortcutGroups(source());
  assert.deepEqual(groups.map((group) => group.id), ["global", "clipboard", "snip", "settings"]);
  assert.deepEqual(groups.map((group) => group.title), ["全局", "剪贴板", "截图", "设置"]);
  for (const group of groups) {
    assert.ok(group.rows.length > 0, `${group.id} 不能为空组`);
    for (const row of group.rows) {
      assert.ok(row.keys.length > 0, `${group.title} 行缺键位`);
      assert.ok(row.keys.every((key) => key.trim().length > 0));
      assert.ok(row.label.trim().length > 0);
    }
  }
});

test("全局组实时来自设置：剪贴板呼出 + 截图六键的符号格式", () => {
  const settings = source();
  const groups = buildShortcutGroups(settings);
  const global = groups.find((group) => group.id === "global")!;
  assert.equal(global.rows.length, 7);
  assert.equal(global.rows[0].keys[0], "⌥⌘V");
  assert.deepEqual(global.rows.slice(1).map((row) => row.keys[0]), ["⌃⇧S", "⌃⇧W", "⌃⇧F", "⌃⇧L", "⌃⇧O", "⌃⇧P"]);
  assert.deepEqual(global.rows.slice(1).map((row) => row.label), ["区域截图", "窗口截图", "全屏截图", "滚动截图", "识别文字", "截图并贴图"]);
});

test("全局组跟随自定义设置变化，不写死默认值", () => {
  const settings = source();
  settings.clipboard.hotkey = { modifiers: ["ctrl", "alt"], key: "Space" };
  settings.snip.hotkey.region = "alt+meta+r";
  settings.snip.hotkey.pin = "shift+meta+p";
  const groups = buildShortcutGroups(settings);
  const values = groups.find((group) => group.id === "global")!.rows.map((row) => row.keys[0]);
  assert.equal(values[0], "⌃⌥空格");
  assert.equal(values[1], "⌥⌘R");
  assert.equal(values[6], "⇧⌘P");
  assert.ok(!values.includes("⌃⇧S"));
  assert.ok(!values.includes("⌃⇧P"));
  const clipboard = groups.find((group) => group.id === "clipboard")!;
  assert.ok(clipboard.rows.some((row) => row.label.startsWith("Quick Mode") && row.keys[0] === "⌃⌥空格"));
});

test("设置未读取：仍有四组，但全局组只给占位、不伪造默认热键", () => {
  const groups = buildShortcutGroups(null);
  assert.equal(groups.length, 4);
  const global = groups.find((group) => group.id === "global")!;
  assert.equal(global.rows.length, 1);
  assert.match(global.rows[0].label, /设置读取/);
  const allKeys = groups.flatMap((group) => group.rows.flatMap((row) => row.keys));
  assert.ok(!allKeys.includes("⌥⌘V"));
  assert.ok(!allKeys.includes("⌃⇧S"));
  for (const group of groups) assert.ok(group.rows.length > 0);
});
