import assert from "node:assert/strict";
import { test } from "node:test";
import { renderTemplate } from "./template.ts";

// 用本地时间构造，避免测试机时区差异。
const NOW = new Date(2026, 11, 16, 23, 5, 9);

test("template renders all documented placeholders in local time", () => {
  assert.equal(
    renderTemplate("{{date}} {{time}} {{datetime}} {{weekday}} {{timestamp}}", NOW),
    `2026-12-16 23:05 2026-12-16 23:05 周三 ${Math.floor(NOW.getTime() / 1000)}`,
  );
});

test("template is case-insensitive and keeps unknown or incomplete tokens", () => {
  assert.equal(renderTemplate("[{{ DATE }}|{{Time }}|{{ WeekDay }}]", NOW), "[2026-12-16|23:05|周三]");
  assert.equal(renderTemplate("a {{unknown}} b {{date", NOW), "a {{unknown}} b {{date");
});
