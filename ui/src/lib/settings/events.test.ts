import assert from "node:assert/strict";
import test from "node:test";
import { defaultSettings } from "./defaults.ts";
import { APP_PRESENTATIONS, EVENTS, PRESENTATIONS, eventById, resolveEvent } from "./events.ts";

test("事件默认值与 core default_config 对齐", () => {
  const enabledIds = ["billingAlert", "billingWindowReset", "billingRecovery"];
  const hapticOn = ["snipCaptured", "clipboardAction"];
  for (const meta of EVENTS) {
    assert.equal(meta.defaults.enabled, enabledIds.includes(meta.id), `${meta.id} enabled`);
    assert.equal(meta.defaults.sound, "builtin");
    assert.equal(meta.defaults.presentation, "bannerSound");
    assert.equal(meta.defaults.haptic, hapticOn.includes(meta.id) ? "standard" : "off", `${meta.id} haptic`);
  }
  assert.equal(eventById("transferFinished")?.defaults.enabled, false, "传输完成默认关（M7 已取消）");
});

test("事件连接状态与系统通知白名单对齐 core", () => {
  const systemIds = EVENTS.filter((meta) => meta.systemNotification).map((meta) => meta.id).sort();
  assert.deepEqual(systemIds, ["billingAlert", "billingRecovery", "billingWindowReset", "systemAlert", "transferFinished"]);
  const connected = EVENTS.filter((meta) => meta.connected).map((meta) => meta.id);
  assert.deepEqual(connected, [
    "billingAlert",
    "billingWindowReset",
    "billingRecovery",
    "snipCaptured",
    "clipboardAction",
    "panelToggle",
    "systemAlert",
  ]);
  assert.equal(eventById("transferFinished")?.connected, false);
  assert.equal(eventById("snipCaptured")?.connected, true);
  for (const meta of EVENTS) {
    if (meta.connected) assert.equal(meta.source, "已接", `${meta.id} source`);
  }
});

test("defaultSettings 通知段包含音色键且默认 tink / 空串", () => {
  const notify = defaultSettings().notify;
  assert.equal(notify.builtinSound, "tink");
  assert.equal(notify.customSoundId, "");
  for (const meta of EVENTS) {
    assert.deepEqual(resolveEvent(notify, meta.id), meta.defaults);
  }
});

test("应用内事件只给提示音 / 静默；系统通知事件保留四档", () => {
  assert.deepEqual(APP_PRESENTATIONS, [
    { id: "bannerSound", title: "提示音" },
    { id: "none", title: "静默" },
  ]);
  assert.deepEqual(PRESENTATIONS.map((item) => item.id), ["banner", "bannerSound", "sound", "none"]);
  assert.equal(PRESENTATIONS[0].title, "仅横幅（静音）", "默认首选为仅横幅（静音）");
});

test("INT-11：标注色与字体族默认值对齐 Rust", () => {
  const annotation = defaultSettings().snip.annotation;
  assert.equal(annotation.color, "#FF3B30");
  assert.equal(annotation.fontFamily, "system");
});
