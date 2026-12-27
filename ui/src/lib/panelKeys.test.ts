import assert from "node:assert/strict";
import test from "node:test";
import {
  registerPanelBack,
  resolvePanelShortcut,
  runPanelBack,
  type PanelKeyEvent,
} from "./panelKeys.ts";

function key(k: string, mods: Partial<PanelKeyEvent> = {}): PanelKeyEvent {
  return { key: k, metaKey: false, ctrlKey: false, altKey: false, shiftKey: false, ...mods };
}

function ctx(over: Partial<{ overlayOpen: boolean; onVisibleTab: boolean; editableTarget: boolean }> = {}) {
  return { overlayOpen: false, onVisibleTab: true, editableTarget: false, ...over };
}

test("⌘1–4 切第 1–4 个可见页签：输入框聚焦也生效，浮层打开或隐藏页不触发", () => {
  for (const digit of ["1", "2", "3", "4"]) {
    assert.deepEqual(resolvePanelShortcut(key(digit, { metaKey: true }), ctx({ editableTarget: true })), {
      type: "tab",
      index: Number(digit) - 1,
    });
  }
  assert.deepEqual(resolvePanelShortcut(key("1", { ctrlKey: true }), ctx()), { type: "tab", index: 0 });
  assert.equal(resolvePanelShortcut(key("1", { metaKey: true }), ctx({ overlayOpen: true })), null);
  assert.equal(resolvePanelShortcut(key("1", { metaKey: true }), ctx({ onVisibleTab: false })), null);
  assert.equal(resolvePanelShortcut(key("5", { metaKey: true }), ctx()), null);
  assert.equal(resolvePanelShortcut(key("1", { metaKey: true, shiftKey: true }), ctx()), null);
});

test("⌘R 刷新：浮层打开/隐藏页不触发；⌘, 设置输入框内也允许", () => {
  assert.deepEqual(resolvePanelShortcut(key("r", { metaKey: true }), ctx({ editableTarget: true })), { type: "refresh" });
  assert.equal(resolvePanelShortcut(key("r", { metaKey: true }), ctx({ overlayOpen: true })), null);
  assert.equal(resolvePanelShortcut(key("R", { metaKey: true }), ctx({ onVisibleTab: false })), null);
  assert.deepEqual(resolvePanelShortcut(key(",", { metaKey: true }), ctx({ editableTarget: true })), { type: "settings" });
  assert.deepEqual(resolvePanelShortcut(key(",", { metaKey: true }), ctx({ overlayOpen: true })), { type: "settings" });
});

test("IME composition 期间一律不触发", () => {
  assert.equal(resolvePanelShortcut(key("1", { metaKey: true, isComposing: true }), ctx()), null);
  assert.equal(resolvePanelShortcut(key("r", { metaKey: true, keyCode: 229 }), ctx()), null);
  assert.equal(resolvePanelShortcut(key("Escape", { isComposing: true }), ctx()), null);
});

test("Esc 交给 App 逐层：浮层、可见页、隐藏深链页各自口径", () => {
  assert.deepEqual(resolvePanelShortcut(key("Escape"), ctx({ overlayOpen: true })), { type: "escape" });
  assert.deepEqual(resolvePanelShortcut(key("Escape"), ctx({ editableTarget: true })), { type: "escape" });
  assert.equal(resolvePanelShortcut(key("Escape"), ctx({ onVisibleTab: false })), null);
  assert.equal(resolvePanelShortcut(key("Escape", { metaKey: true }), ctx()), null);
});

test("? 在输入框内不拦截；⌘/ 浮层打开时不重复触发", () => {
  assert.deepEqual(resolvePanelShortcut(key("?", { shiftKey: true }), ctx()), { type: "shortcuts" });
  assert.equal(resolvePanelShortcut(key("?", { shiftKey: true }), ctx({ editableTarget: true })), null);
  assert.equal(resolvePanelShortcut(key("?", { shiftKey: true }), ctx({ overlayOpen: true })), null);
  assert.deepEqual(resolvePanelShortcut(key("/", { metaKey: true }), ctx({ editableTarget: true })), { type: "shortcuts" });
  assert.equal(resolvePanelShortcut(key("/", { metaKey: true }), ctx({ overlayOpen: true })), null);
});

test("详情返回注册表：按页签返回上一层，主屏返回 false 由 App 收起面板", () => {
  let depth = 1;
  const off = registerPanelBack("billing", () => {
    if (depth <= 0) return false;
    depth -= 1;
    return true;
  });
  assert.equal(runPanelBack("billing"), true);
  assert.equal(runPanelBack("billing"), false);
  assert.equal(runPanelBack("token"), false);
  off();
  assert.equal(runPanelBack("billing"), false);
});
