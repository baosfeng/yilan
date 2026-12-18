import assert from "node:assert/strict";
import test from "node:test";
import type { Settings } from "./types";
import {
  harnessRootPath,
  tokenIntervalMs,
  tokenIntervalSeconds,
  tokenSourceEnabled,
  tokenSourceRootPath,
} from "./token_api.ts";

function baseSettings(): Settings {
  return {
    token: {
      autoIndex: { enabled: true, interval: 60_000 },
      selectedSource: "all",
      source: { dsh: { enabled: true, rootPath: "" } },
    },
  } as unknown as Settings;
}

test("来源默认：七类均启用，缺失条目按 true", () => {
  const settings = baseSettings();
  for (const id of ["dsh", "claude-code", "codex", "opencode", "gemini", "copilot", "openclaw"]) {
    assert.equal(tokenSourceEnabled(settings, id), true, id);
  }
  assert.equal(tokenSourceRootPath(settings, "dsh"), "");
  assert.equal(tokenSourceRootPath(settings, "claude-code"), "");
});

test("显式开关覆盖默认值", () => {
  const settings = baseSettings();
  settings.token.source.dsh.enabled = false;
  settings.token.source["claude-code"] = { enabled: true, rootPath: "/tmp/cc" };
  settings.token.source.codex = { enabled: false, rootPath: "" };
  assert.equal(tokenSourceEnabled(settings, "dsh"), false);
  assert.equal(tokenSourceEnabled(settings, "claude-code"), true);
  assert.equal(tokenSourceEnabled(settings, "codex"), false);
  assert.equal(tokenSourceEnabled(settings, "opencode"), true, "缺失条目仍按 true");
  assert.equal(tokenSourceRootPath(settings, "claude-code"), "/tmp/cc");
});

test("间隔：秒↔毫秒对齐并按 60s–3600s 夹紧", () => {
  assert.equal(tokenIntervalMs(60), 60_000);
  assert.equal(tokenIntervalMs(300), 300_000);
  assert.equal(tokenIntervalMs(10), 60_000);
  assert.equal(tokenIntervalMs(99_999), 3_600_000);
  assert.equal(tokenIntervalMs(Number.NaN), 60_000);
  assert.equal(tokenIntervalSeconds(60_000), 60);
  assert.equal(tokenIntervalSeconds(300_000), 300);
  assert.equal(tokenIntervalSeconds(61_500), 62);
});

test("harness.sessionsRootPath 优先顶层键，兼容 mock 旧形状", () => {
  const settings = baseSettings();
  assert.equal(harnessRootPath(settings), "");
  settings.token.harness = { sessionsRootPath: "/tmp/legacy" };
  assert.equal(harnessRootPath(settings), "/tmp/legacy");
  settings.harness = { sessionsRootPath: "/tmp/top" };
  assert.equal(harnessRootPath(settings), "/tmp/top");
});
