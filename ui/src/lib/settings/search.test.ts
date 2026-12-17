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

test("87 条设置项全部登记（M14 三页真实行替换旧占位 + M13.5 系统告警 + M11.5 输出增强），每条都归属一个分类", () => {
  assert.equal(ITEMS.length, 87);
  for (const item of ITEMS) assert.ok(SECTIONS.some((section) => section.id === item.section));
});

test("Token / 系统 / 权限三页已从空态转 P0，不再带 pending", () => {
  for (const id of ["token", "system", "permissions"] as const) {
    const section = SECTIONS.find((item) => item.id === id);
    assert.ok(section, `${id} 应在目录里`);
    assert.equal(section?.phase, "P0");
    assert.equal(section?.pending, undefined);
  }
});

test("三页新增搜索锚点能命中真实页面行", () => {
  const has = (query: string, section: string, key: string) =>
    assert.ok(
      find(query).some((item) => item.section === section && item.key === key),
      `${query} 应命中 ${section}/${key}`,
    );
  has("重建索引", "token", "tokenRebuild");
  has("解压", "token", "decompressor");
  has("采样周期", "system", "sampleInterval");
  // 「屏幕录制」「开机自启」在截图 / 通用页也有同名行：权限页必须同时可命中。
  has("屏幕录制", "permissions", "permission-screen_recording");
  has("开机自启", "permissions", "permission-autostart");
  has("菜单栏密度", "general", "menubarDensity");
  has("菜单栏布局", "general", "menubarLayout");
});
