import assert from "node:assert/strict";
import test from "node:test";
import { defaultSettings } from "./settings/defaults.ts";
import {
  buildShortcutGroups,
  cycleFocusIndex,
  isImeComposing,
  matchesHotkeyEvent,
  pageShortcutGroup,
  popupShortcutGroup,
  resolvePopupEnter,
  resolvePopupQuickPaste,
  routePopupSearchFieldKey,
  type PopupKeyEvent,
} from "./shortcuts.ts";

function source() {
  const settings = defaultSettings();
  return { clipboard: settings.clipboard, snip: settings.snip };
}

function key(k: string, mods: Partial<PopupKeyEvent> = {}): PopupKeyEvent {
  return { key: k, metaKey: false, ctrlKey: false, altKey: false, shiftKey: false, ...mods };
}

function groupKeys(groups: ReturnType<typeof buildShortcutGroups>, id: string): string[] {
  const group = groups.find((entry) => entry.id === id);
  assert.ok(group, `缺少分组 ${id}`);
  return group.rows.flatMap((row) => row.keys);
}

test("速查固定八组，按适用界面分组且每组非空", () => {
  const groups = buildShortcutGroups(source());
  assert.deepEqual(groups.map((group) => group.id), ["global", "clipboard", "clipboardPage", "snip", "ocr", "pin", "history", "settings"]);
  assert.deepEqual(groups.map((group) => group.title), [
    "全局热键",
    "历史剪贴板弹窗",
    "独立剪贴板页面",
    "截图覆盖层",
    "OCR 结果面板",
    "贴图窗口",
    "截图历史",
    "设置窗口",
  ]);
  for (const group of groups) {
    assert.ok(group.rows.length > 0, `${group.id} 不能为空组`);
    for (const row of group.rows) {
      assert.ok(row.keys.length > 0, `${group.title} 行缺键位`);
      assert.ok(row.keys.every((item) => item.trim().length > 0));
      assert.ok(row.label.trim().length > 0);
    }
  }
});

test("全局热键组实时来自设置：剪贴板呼出 + 截图六键 + 贴图找回", () => {
  const global = buildShortcutGroups(source()).find((group) => group.id === "global")!;
  assert.equal(global.rows.length, 8);
  assert.equal(global.rows[0].keys[0], "⌥⌘V");
  assert.deepEqual(global.rows.slice(1, 7).map((row) => row.keys[0]), ["⌃⇧S", "⌃⇧W", "⌃⇧F", "⌃⇧L", "⌃⇧O", "⌃⇧P"]);
  assert.deepEqual(global.rows.slice(1, 7).map((row) => row.label), ["区域截图", "窗口截图", "全屏截图", "滚动截图", "识别文字", "截图并贴图"]);
  assert.deepEqual(global.rows[7].keys, ["⌃⇧V"]);
  assert.match(global.rows[7].label, /找回穿透贴图/);
});

test("全局组跟随自定义设置变化，不写死默认值", () => {
  const settings = source();
  settings.clipboard.hotkey = { modifiers: ["ctrl", "alt"], key: "Space" };
  settings.snip.hotkey.region = "alt+meta+r";
  settings.snip.hotkey.pin = "shift+meta+p";
  const values = buildShortcutGroups(settings).find((group) => group.id === "global")!.rows.map((row) => row.keys[0]);
  assert.equal(values[0], "⌃⌥空格");
  assert.equal(values[1], "⌥⌘R");
  assert.equal(values[6], "⇧⌘P");
  assert.equal(values[7], "⌃⇧V");
  assert.ok(!values.includes("⌃⇧S"));
  assert.ok(!values.includes("⌃⇧P"));
});

test("设置未读取：仍有八组，全局组只给占位、不伪造默认热键", () => {
  const groups = buildShortcutGroups(null);
  assert.equal(groups.length, 8);
  const global = groups.find((group) => group.id === "global")!;
  assert.equal(global.rows.length, 1);
  assert.match(global.rows[0].label, /设置读取/);
  const globalKeys = global.rows.flatMap((row) => row.keys);
  assert.ok(!globalKeys.includes("⌥⌘V"));
  assert.ok(!globalKeys.includes("⌃⇧S"));
  assert.ok(!globalKeys.includes("⌃⇧V"));
  for (const group of groups) assert.ok(group.rows.length > 0);
});

test("弹窗组只列弹窗真实分支：⇧↵ 纯文本（⌥↵ 别名）、⌘1–9 与 ⌥⌘1–9，不含页面键与未实现键", () => {
  const groups = buildShortcutGroups(source());
  const popup = groups.find((group) => group.id === "clipboard")!;
  assert.deepEqual(popup, popupShortcutGroup());
  const keys = groupKeys(groups, "clipboard");
  for (const k of [
    "↑↓", "←→", "Home", "End", "PageUp/PageDown", "⌘←/→", "Tab", "⇧←/→",
    "↵", "⇧↵", "⌘↵", "⌘1–9", "⌥⌘1–9",
    "⌘F", "?", "空格", "⌘D", "⌘E", "⌘R", "⌘S", "Delete", "⌘T", "⌘Z", "Esc",
  ]) {
    assert.ok(keys.includes(k), `弹窗速查缺键位 ${k}`);
  }
  const plain = popup.rows.find((row) => row.keys.includes("⇧↵"));
  assert.ok(plain);
  assert.match(plain!.label, /纯文本/);
  assert.match(plain!.label, /⌥↵/);
  for (const forbidden of ["P", "⌘⇧M", "⌘V", "⌥⌘V", "⇧⌘1–9", "⇧⌘1-9", "⌥↵", "⌘⇧1–9"]) {
    assert.ok(!keys.includes(forbidden), `弹窗速查不应列 ${forbidden}`);
  }
  assert.ok(!popup.rows.some((row) => /Quick Mode/.test(row.label) || /Quick Mode/.test(row.keys.join(""))));
  assert.ok(popup.rows.some((row) => row.keys.includes("⌘1–9") && /设置/.test(row.label)));
  // D11：收藏口径统一为「按置顶设置重排」，不再写「不重排」。
  const fav = popup.rows.find((row) => row.keys.includes("⌘D"));
  assert.ok(fav);
  assert.doesNotMatch(fav!.label, /不重排/);
  assert.match(fav!.label, /置顶/);
  // D7：粘贴行注明「粘贴后保持打开」条件。
  assert.match(popup.rows.find((row) => row.keys.includes("↵"))!.label, /保持打开/);
});

test("独立剪贴板页面组只列页面真实键位（P / ⌘⇧M / ⌘V / Tab / ⌘A / Space / Quick Mode / PageUp·PageDown）", () => {
  const groups = buildShortcutGroups(source());
  const page = groups.find((group) => group.id === "clipboardPage")!;
  assert.deepEqual(page, pageShortcutGroup());
  assert.equal(page.title, "独立剪贴板页面");
  const keys = page.rows.flatMap((row) => row.keys);
  for (const k of [
    "↑↓", "←→", "Home", "End", "PageUp/PageDown", "Tab", "⇧←/→",
    "↵", "⇧↵", "⌘V", "⌘1–9", "⌘F", "⌘⇧M", "?", "P", "⌘A", "Space", "Delete", "Esc",
  ]) {
    assert.ok(keys.includes(k), `页面速查缺键位 ${k}`);
  }
  assert.ok(page.rows.some((row) => /Quick Mode/.test(row.keys.join("") + row.label)));
  assert.ok(page.rows.some((row) => row.keys.includes("P") && /置顶/.test(row.label) && !/不重排/.test(row.label)));
  // 页面组与弹窗组互不混入。
  const popup = groups.find((group) => group.id === "clipboard")!;
  const popupKeys = popup.rows.flatMap((row) => row.keys);
  for (const k of ["P", "⌘⇧M", "⌘V", "⌘A", "Space", "Quick Mode"]) {
    assert.ok(!popupKeys.includes(k), `弹窗速查不应列 ${k}`);
  }
});

test("其余界面组只列各界面真实键位", () => {
  const groups = buildShortcutGroups(source());
  const snip = groupKeys(groups, "snip");
  for (const k of ["↵", "⌘S", "⌘C", "⌘⇧C", "F1", "Esc", "Tab", "⇧Tab", "⌘Z", "⌘Y", "⌘⇧Z", "⌘⌫", "⌘A", "⌘F", "⌘O", "1–9"]) {
    assert.ok(snip.includes(k), `截图覆盖层缺键位 ${k}`);
  }
  const ocr = groupKeys(groups, "ocr");
  for (const k of ["⌘C", "⌘A", "↵", "Esc"]) assert.ok(ocr.includes(k), `OCR 面板缺键位 ${k}`);
  const pin = groupKeys(groups, "pin");
  for (const k of ["⌘C", "⌘S", "⌘W", "Esc", "⇧Esc", "Space", "⌃⇧V", "⌘⇧C"]) assert.ok(pin.includes(k), `贴图窗口缺键位 ${k}`);
  const history = groupKeys(groups, "history");
  for (const k of ["↑↓", "↵", "⌘C", "⌘F", "Delete", "⌘Z", "Esc"]) assert.ok(history.includes(k), `截图历史缺键位 ${k}`);
  const settings = groupKeys(groups, "settings");
  for (const k of ["⌘F", "Esc", "⌘W"]) assert.ok(settings.includes(k), `设置窗口缺键位 ${k}`);
});

test("Enter 模式：⇧↵ 与 ⌥↵ 同为纯文本，⌘↵ 仅复制，⌘⌥↵ 归粘贴栈", () => {
  assert.equal(resolvePopupEnter(key("Enter")), "paste");
  assert.equal(resolvePopupEnter(key("Enter", { shiftKey: true })), "plain");
  assert.equal(resolvePopupEnter(key("Enter", { altKey: true })), "plain");
  assert.equal(resolvePopupEnter(key("Enter", { altKey: true, shiftKey: true })), "plain");
  assert.equal(resolvePopupEnter(key("Enter", { metaKey: true })), "copy");
  assert.equal(resolvePopupEnter(key("Enter", { ctrlKey: true })), "copy");
  assert.equal(resolvePopupEnter(key("Enter", { metaKey: true, shiftKey: true })), null);
  assert.equal(resolvePopupEnter(key("Enter", { metaKey: true, altKey: true })), null);
  assert.equal(resolvePopupEnter(key("Enter", { ctrlKey: true, altKey: true })), null);
  assert.equal(resolvePopupEnter(key("a", { metaKey: true })), null);
});

test("快贴键：⌘1–9 快贴、⌥⌘1–9 纯文本；⇧⌘1–9 未实现不匹配", () => {
  assert.deepEqual(resolvePopupQuickPaste(key("1", { metaKey: true })), { n: 1, plain: false });
  assert.deepEqual(resolvePopupQuickPaste(key("9", { ctrlKey: true })), { n: 9, plain: false });
  assert.deepEqual(resolvePopupQuickPaste(key("3", { metaKey: true, altKey: true })), { n: 3, plain: true });
  assert.equal(resolvePopupQuickPaste(key("1", { metaKey: true, shiftKey: true })), null);
  assert.equal(resolvePopupQuickPaste(key("0", { metaKey: true })), null);
  assert.equal(resolvePopupQuickPaste(key("1")), null);
});

test("搜索框键位路由：? ←→ Home End ⇧←→ 归原生，↑↓ 归列表", () => {
  for (const k of ["?", "ArrowLeft", "ArrowRight", "Home", "End"]) {
    assert.equal(routePopupSearchFieldKey(key(k)), "native", `${k} 应放行原生`);
  }
  assert.equal(routePopupSearchFieldKey(key("ArrowLeft", { shiftKey: true })), "native");
  assert.equal(routePopupSearchFieldKey(key("ArrowRight", { shiftKey: true })), "native");
  assert.equal(routePopupSearchFieldKey(key("ArrowUp")), "list");
  assert.equal(routePopupSearchFieldKey(key("ArrowDown")), "list");
  assert.equal(routePopupSearchFieldKey(key("?", { metaKey: true })), null);
  assert.equal(routePopupSearchFieldKey(key("a")), null);
});

test("IME composition 期间不拦截任何键", () => {
  assert.equal(isImeComposing({ isComposing: true }), true);
  assert.equal(isImeComposing({ isComposing: false, keyCode: 229 }), true);
  assert.equal(isImeComposing({ isComposing: false, keyCode: 13 }), false);
});

test("浮层 Tab 焦点循环下标", () => {
  assert.equal(cycleFocusIndex(-1, 3, false), 0);
  assert.equal(cycleFocusIndex(-1, 3, true), 2);
  assert.equal(cycleFocusIndex(0, 3, true), 2);
  assert.equal(cycleFocusIndex(2, 3, false), 0);
  assert.equal(cycleFocusIndex(1, 3, false), 2);
  assert.equal(cycleFocusIndex(1, 3, true), 0);
  assert.equal(cycleFocusIndex(0, 0, false), -1);
});

test("弹窗重新唤起读取设置里的 clipboard.hotkey（含 ⌥V 的物理键码）", () => {
  const hotkey = source().clipboard.hotkey;
  assert.equal(matchesHotkeyEvent(hotkey, { key: "√", code: "KeyV", metaKey: true, altKey: true, ctrlKey: false, shiftKey: false }), true);
  assert.equal(matchesHotkeyEvent(hotkey, { key: "v", code: "KeyV", metaKey: true, altKey: true, ctrlKey: false, shiftKey: false }), true);
  assert.equal(matchesHotkeyEvent(hotkey, { key: "v", code: "KeyV", metaKey: false, altKey: true, ctrlKey: true, shiftKey: false }), false);
  const custom = { modifiers: ["ctrl", "alt"], key: "Space" };
  assert.equal(matchesHotkeyEvent(custom, { key: " ", code: "Space", metaKey: false, altKey: true, ctrlKey: true, shiftKey: false }), true);
  assert.equal(matchesHotkeyEvent(custom, { key: "v", code: "KeyV", metaKey: true, altKey: true, ctrlKey: false, shiftKey: false }), false);
  assert.equal(matchesHotkeyEvent({ modifiers: [], key: "" }, { key: "v", code: "KeyV", metaKey: true, altKey: true, ctrlKey: false, shiftKey: false }), false);
  assert.equal(matchesHotkeyEvent(null, { key: "v", code: "KeyV", metaKey: true, altKey: true, ctrlKey: false, shiftKey: false }), false);
});
