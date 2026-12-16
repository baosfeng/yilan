import assert from "node:assert/strict";
import test from "node:test";
import { searchSettings } from "./search.ts";
import { ITEMS, SECTIONS, visibleSections } from "./catalog.ts";

const find = (query: string, limit = 10) => searchSettings(ITEMS, query, limit);

test("空查询不返回结果", () => {
  assert.deepEqual(find(""), []);
  assert.deepEqual(find("   "), []);
});

test("按设置项名称过滤：保留 → 剪贴板保留天数", () => {
  const hits = find("保留");
  assert.ok(hits.length >= 1);
  assert.equal(hits[0].label, "保留天数");
  assert.equal(hits[0].section, "clipboard");
});

test("分类名也能搜到该页的行，且排在标题命中之后", () => {
  const hits = find("额度");
  assert.ok(hits.some((hit) => hit.section === "providers"));
  assert.equal(hits[0].label, "额度用尽提醒");
  assert.ok(hits[0].rank <= hits[hits.length - 1].rank);
});

test("同义词命中（深色 → 主题）", () => {
  const hits = find("深色");
  assert.equal(hits[0].label, "主题");
});

test("limit 生效", () => {
  assert.ok(find("a", 3).length <= 3);
});

test("11 分类齐全，互传在表里但不进侧栏", () => {
  assert.equal(SECTIONS.length, 11);
  assert.ok(SECTIONS.some((section) => section.id === "transfer" && section.hidden));
  assert.equal(visibleSections().length, 10);
});

test("77 行设置项全部登记（契约 76 行 + M13.5 系统告警），每条都归属一个分类", () => {
  assert.equal(ITEMS.length, 77);
  for (const item of ITEMS) assert.ok(SECTIONS.some((section) => section.id === item.section));
});
